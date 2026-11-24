use crate::OfflineError;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct DownloadPlan {
    pub(super) urls: Vec<String>,
    pub(super) fingerprint: String,
    pub(super) codec: Option<String>,
    pub(super) sample_rate: Option<u32>,
    pub(super) bit_depth: Option<u32>,
}

#[derive(Debug, Clone, Default)]
struct SegmentTemplate {
    initialization: String,
    media: String,
    start_number: u64,
    timescale: String,
    durations: Vec<String>,
}

const MAX_SEGMENTS: usize = 20_000;

#[derive(Debug, Clone, Default)]
struct Representation {
    id: String,
    bandwidth: u64,
    codecs: String,
    sample_rate: Option<u32>,
    template: SegmentTemplate,
}

struct Tag<'a>(&'a str);

impl<'a> Tag<'a> {
    fn name(&self) -> &'a str {
        let end = self
            .0
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(self.0.len());
        let name = &self.0[..end];
        name.rsplit(':').next().unwrap_or(name)
    }

    fn attribute(&self, name: &str) -> Option<String> {
        let mut rest = self.0;
        loop {
            let (before, after) = rest.split_once('=')?;
            let quote = after.trim_start().chars().next()?;
            let value_and_rest = after.trim_start().strip_prefix(quote)?;
            let (value, next) = value_and_rest.split_once(quote)?;
            if before.split_whitespace().last() == Some(name) {
                return Some(unescape(value));
            }
            rest = next;
        }
    }
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn list_tags(manifest: &str) -> impl Iterator<Item = &str> {
    manifest
        .split('<')
        .skip(1)
        .filter_map(|part| part.split_once('>').map(|(tag, _)| tag))
        .filter(|tag| !tag.starts_with(['?', '!']))
}

pub(super) fn parse_plan(manifest: &str) -> Result<DownloadPlan, OfflineError> {
    let mut shared_template = SegmentTemplate::default();
    let mut representations: Vec<Representation> = Vec::new();
    let mut is_in_representation = false;
    for text in list_tags(manifest) {
        if let Some(name) = text.strip_prefix('/') {
            if name.trim().ends_with("Representation") {
                is_in_representation = false;
            }
            continue;
        }
        let tag = Tag(text);
        match tag.name() {
            "ContentProtection" | "pssh" => return Err(OfflineError::Protected),
            "Period" if !representations.is_empty() => return Err(OfflineError::UnsupportedMedia),
            "BaseURL" | "SegmentList" | "SegmentBase" => {
                return Err(OfflineError::UnsupportedMedia)
            }
            "AdaptationSet" => shared_template = SegmentTemplate::default(),
            "Representation" => {
                is_in_representation = !text.ends_with('/');
                representations.push(Representation {
                    id: tag.attribute("id").unwrap_or_default(),
                    bandwidth: parse_number(&tag, "bandwidth").unwrap_or_default(),
                    codecs: tag.attribute("codecs").unwrap_or_default(),
                    sample_rate: parse_number(&tag, "audioSamplingRate").map(|rate| rate as u32),
                    template: shared_template.clone(),
                });
            }
            "SegmentTemplate" | "S" => {
                let template = match representations.last_mut() {
                    Some(representation) if is_in_representation => &mut representation.template,
                    _ => &mut shared_template,
                };
                read_template(&tag, template)?;
            }
            _ => {}
        }
    }
    let representation = representations
        .into_iter()
        .max_by_key(|representation| representation.bandwidth)
        .ok_or(OfflineError::UnsupportedMedia)?;
    describe_plan(representation)
}

fn parse_number(tag: &Tag, name: &str) -> Option<u64> {
    tag.attribute(name).and_then(|value| value.parse().ok())
}

fn read_template(tag: &Tag, template: &mut SegmentTemplate) -> Result<(), OfflineError> {
    if tag.name() == "S" {
        let duration = tag.attribute("d").ok_or(OfflineError::UnsupportedMedia)?;
        let repeat_count = match tag.attribute("r") {
            Some(text) => text.parse().map_err(|_| OfflineError::UnsupportedMedia)?,
            None => 0,
        };
        if repeat_count >= MAX_SEGMENTS - template.durations.len().min(MAX_SEGMENTS) {
            return Err(OfflineError::UnsupportedMedia);
        }
        template
            .durations
            .extend(std::iter::repeat_n(duration, repeat_count + 1));
        return Ok(());
    }
    *template = SegmentTemplate {
        initialization: tag.attribute("initialization").unwrap_or_default(),
        media: tag.attribute("media").unwrap_or_default(),
        start_number: parse_number(tag, "startNumber").unwrap_or(1),
        timescale: tag.attribute("timescale").unwrap_or_default(),
        durations: Vec::new(),
    };
    Ok(())
}

fn describe_plan(representation: Representation) -> Result<DownloadPlan, OfflineError> {
    let template = &representation.template;
    let mut urls = vec![expand(&template.initialization, &representation.id, None)?];
    for (number, _) in (template.start_number..).zip(&template.durations) {
        urls.push(expand(&template.media, &representation.id, Some(number))?);
    }
    if urls.len() == 1 {
        return Err(OfflineError::UnsupportedMedia);
    }
    let codec = match representation.codecs.to_uppercase() {
        codecs if codecs.contains("FLAC") => Some("FLAC".to_string()),
        codecs => codecs
            .split('.')
            .next()
            .filter(|codec| !codec.is_empty())
            .map(str::to_string),
    };
    Ok(DownloadPlan {
        urls,
        fingerprint: format!(
            "{}/{}/{}/{}/{}",
            representation.id,
            representation.bandwidth,
            representation.codecs,
            template.timescale,
            template.durations.join(",")
        ),
        codec,
        sample_rate: representation.sample_rate,
        bit_depth: representation
            .id
            .split(',')
            .nth(2)
            .and_then(|text| text.parse().ok()),
    })
}

fn expand(
    template: &str,
    representation_id: &str,
    number: Option<u64>,
) -> Result<String, OfflineError> {
    let mut url = template.replace("$RepresentationID$", representation_id);
    if let Some(number) = number {
        url = url.replace("$Number$", &number.to_string());
    }
    let is_absolute = url.starts_with("https://") || url.starts_with("http://");
    if !is_absolute || url.contains('$') {
        return Err(OfflineError::UnsupportedMedia);
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::{parse_plan, DownloadPlan};
    use crate::OfflineError;

    const MANIFEST: &str = r#"<?xml version='1.0' encoding='UTF-8'?><MPD
        xmlns:cenc="urn:mpeg:cenc:2013" type="static"><Period id="0">
        <AdaptationSet id="0" contentType="audio" mimeType="audio/mp4">
        <Role schemeIdUri="urn:mpeg:dash:role:2011" value="main"/>
        <Representation id="FLAC,44100,16" codecs="flac" bandwidth="790527"
            audioSamplingRate="44100">
        <AudioChannelConfiguration schemeIdUri="x" value="2"/>
        <SegmentTemplate timescale="44100" startNumber="1"
            initialization="https://m.example/a/0.mp4?token=1~a=&amp;info=b"
            media="https://m.example/a/$Number$.mp4?token=1~a=&amp;info=b">
        <SegmentTimeline><S d="176128" r="1"/><S d="900"/></SegmentTimeline>
        </SegmentTemplate></Representation></AdaptationSet></Period></MPD>"#;

    #[test]
    fn a_manifest_lists_its_segments_in_order() {
        let plan = parse_plan(MANIFEST).unwrap();
        let urls = ["0", "1", "2", "3"]
            .map(|number| format!("https://m.example/a/{number}.mp4?token=1~a=&info=b"));
        assert_eq!(
            plan,
            DownloadPlan {
                urls: urls.to_vec(),
                fingerprint: "FLAC,44100,16/790527/flac/44100/176128,176128,900".into(),
                codec: Some("FLAC".into()),
                sample_rate: Some(44_100),
                bit_depth: Some(16),
            }
        );
    }

    #[test]
    fn the_best_of_several_representations_is_taken() {
        let other = r#"<Representation id="AACLC" codecs="mp4a.40.2" bandwidth="9"/>"#;
        let manifest = MANIFEST.replace("<Representation", &format!("{other}<Representation"));
        assert_eq!(
            parse_plan(&manifest).unwrap().codec.as_deref(),
            Some("FLAC")
        );
    }

    #[test]
    fn a_template_shared_by_the_set_is_used() {
        let manifest = MANIFEST
            .replace("</SegmentTemplate></Representation>", "</SegmentTemplate>")
            .replace(
                "<Representation id=\"FLAC,44100,16\" codecs=\"flac\" bandwidth=\"790527\"\n            audioSamplingRate=\"44100\">",
                "",
            )
            .replace(
                "</AdaptationSet>",
                "<Representation id=\"AACLC\" codecs=\"mp4a.40.2\"/></AdaptationSet>",
            );
        let plan = parse_plan(&manifest).unwrap();
        assert_eq!(plan.urls.len(), 4);
        assert_eq!(plan.codec.as_deref(), Some("MP4A"));
    }

    #[test]
    fn protected_manifests_are_refused() {
        for protection in [
            r#"<ContentProtection schemeIdUri="urn:mpeg:dash:mp4protection:2011"/>"#,
            "<cenc:pssh>AAAA</cenc:pssh>",
        ] {
            let manifest =
                MANIFEST.replace("<Representation", &format!("{protection}<Representation"));
            assert!(matches!(
                parse_plan(&manifest),
                Err(OfflineError::Protected)
            ));
        }
    }

    #[test]
    fn manifests_that_cannot_be_followed_exactly_are_refused() {
        let broken_manifests = [
            String::new(),
            MANIFEST.replace("https://m.example", ""),
            MANIFEST.replace("$Number$", "$Time$"),
            MANIFEST.replace("<S d=\"176128\" r=\"1\"/><S d=\"900\"/>", ""),
            MANIFEST.replace("<Representation", "<BaseURL>x</BaseURL><Representation"),
            MANIFEST.replace("r=\"1\"", "r=\"-1\""),
            MANIFEST.replace("r=\"1\"", "r=\"18446744073709551615\""),
            MANIFEST.replace("r=\"1\"", "r=\"99999999\""),
            MANIFEST.replace("<S d=\"900\"/>", "<S t=\"0\"/>"),
            MANIFEST.replace("</Period>", "</Period><Period id=\"1\"></Period>"),
        ];
        for manifest in broken_manifests {
            assert!(matches!(
                parse_plan(&manifest),
                Err(OfflineError::UnsupportedMedia)
            ));
        }
    }
}
