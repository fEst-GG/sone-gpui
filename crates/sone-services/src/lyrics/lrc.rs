#[derive(Debug, Clone, PartialEq)]
pub struct LrcWord {
    pub time_secs: f32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LrcLine {
    pub time_secs: f32,
    pub text: String,
    pub words: Vec<LrcWord>,
}

impl LrcLine {
    pub fn new(time_secs: f32, text: impl Into<String>) -> Self {
        Self {
            time_secs,
            text: text.into(),
            words: Vec::new(),
        }
    }
}

struct Tag {
    time_secs: f32,
    len: usize,
}

fn read_digits(bytes: &[u8], start: usize, min: usize, max: usize) -> Option<(u32, usize)> {
    let count = bytes[start..]
        .iter()
        .take(max)
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if count < min {
        return None;
    }
    let value = bytes[start..start + count]
        .iter()
        .fold(0, |value, digit| value * 10 + u32::from(digit - b'0'));
    Some((value, count))
}

fn read_tag(line: &str, open: u8, close: u8) -> Option<Tag> {
    let bytes = line.as_bytes();
    if bytes.first() != Some(&open) {
        return None;
    }
    let (minutes, count) = read_digits(bytes, 1, 1, 3)?;
    let mut index = 1 + count;
    if bytes.get(index) != Some(&b':') {
        return None;
    }
    let (seconds, count) = read_digits(bytes, index + 1, 2, 2)?;
    index += 1 + count;
    let mut millis = 0;
    if matches!(bytes.get(index), Some(b'.' | b':')) {
        let (fraction, count) = read_digits(bytes, index + 1, 1, 3)?;
        millis = match count {
            1 => fraction * 100,
            2 => fraction * 10,
            _ => fraction,
        };
        index += 1 + count;
    }
    if bytes.get(index) != Some(&close) {
        return None;
    }
    Some(Tag {
        time_secs: (minutes * 60 + seconds) as f32 + millis as f32 / 1000.,
        len: index + 1,
    })
}

fn read_offset_secs(line: &str) -> Option<f32> {
    let value = line.strip_prefix("[offset:")?.strip_suffix(']')?;
    let millis: i32 = value.trim().parse().ok()?;
    Some(millis as f32 / 1000.)
}

fn build_words(
    text: &str,
    marks: &[(f32, usize)],
    line_secs: f32,
    offset_secs: f32,
) -> Vec<LrcWord> {
    let mut starts = vec![(line_secs, 0)];
    starts.extend(
        marks
            .iter()
            .map(|&(time, at)| ((time - offset_secs).max(0.), at)),
    );
    let mut words: Vec<LrcWord> = Vec::new();
    for (index, &(time_secs, start)) in starts.iter().enumerate() {
        let end = starts.get(index + 1).map_or(text.len(), |next| next.1);
        let segment = &text[start..end];
        if segment.trim().is_empty() {
            continue;
        }
        words.push(LrcWord {
            time_secs,
            text: segment.to_string(),
        });
    }
    if let Some(first) = words.first_mut() {
        first.text = first.text.trim_start().to_string();
    }
    if let Some(last) = words.last_mut() {
        last.text = last.text.trim_end().to_string();
    }
    words
}

pub fn parse_lrc(subtitles: &str) -> Vec<LrcLine> {
    let mut offset_secs = 0.;
    let mut lines = Vec::new();
    for raw in subtitles.split('\n') {
        let line = raw.trim();
        if let Some(offset) = read_offset_secs(line) {
            offset_secs = offset;
            continue;
        }
        let mut times = Vec::new();
        let mut marks = Vec::new();
        let mut text = String::new();
        let mut rest = line;
        while let Some(character) = rest.chars().next() {
            if let Some(tag) = read_tag(rest, b'[', b']') {
                times.push(tag.time_secs);
                rest = &rest[tag.len..];
            } else if let Some(tag) = read_tag(rest, b'<', b'>') {
                marks.push((tag.time_secs, text.len()));
                rest = &rest[tag.len..];
            } else {
                text.push(character);
                rest = &rest[character.len_utf8()..];
            }
        }
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let is_timed_once = times.len() == 1 && !marks.is_empty();
        for &time_secs in &times {
            let time_secs = (time_secs - offset_secs).max(0.);
            let words = match is_timed_once {
                true => build_words(&text, &marks, time_secs, offset_secs),
                false => Vec::new(),
            };
            let line_text = match words.is_empty() {
                true => trimmed.to_string(),
                false => words.iter().map(|word| word.text.as_str()).collect(),
            };
            lines.push(LrcLine {
                time_secs,
                text: line_text,
                words,
            });
        }
    }
    lines.sort_by(|first, second| first.time_secs.total_cmp(&second.time_secs));
    lines
}

pub fn find_active_word(words: &[LrcWord], position_secs: f32) -> Option<usize> {
    words
        .iter()
        .rposition(|word| position_secs >= word.time_secs)
}

fn format_time(time_secs: f32, open: char, close: char) -> String {
    let millis = (time_secs * 1000.).round() as u32;
    format!(
        "{open}{:02}:{:02}.{:03}{close}",
        millis / 60_000,
        millis / 1000 % 60,
        millis % 1000
    )
}

pub fn format_lrc(lines: &[LrcLine]) -> String {
    let format_line = |line: &LrcLine| {
        let text = match line.words.is_empty() {
            true => line.text.clone(),
            false => line
                .words
                .iter()
                .map(|word| format!("{}{}", format_time(word.time_secs, '<', '>'), word.text))
                .collect(),
        };
        format!("{} {text}", format_time(line.time_secs, '[', ']'))
    };
    lines.iter().map(format_line).collect::<Vec<_>>().join("\n")
}

pub fn find_active_line(lines: &[LrcLine], position_secs: f32) -> Option<usize> {
    lines
        .iter()
        .rposition(|line| position_secs >= line.time_secs)
}

#[cfg(test)]
mod tests {
    use super::{find_active_line, find_active_word, format_lrc, parse_lrc, LrcLine, LrcWord};

    fn line(time_secs: f32, text: &str) -> LrcLine {
        LrcLine::new(time_secs, text)
    }

    fn word(time_secs: f32, text: &str) -> LrcWord {
        LrcWord {
            time_secs,
            text: text.into(),
        }
    }

    #[test]
    fn timestamps_with_one_two_or_three_fraction_digits_and_both_separators_parse() {
        let lines = parse_lrc(
            "[00:01.5] a\n[00:02.25] b\n[00:03.125] c\n[00:04:5] d\n[01:05] e\n[1:06.00] f\n\
             [100:00.00] g",
        );
        let times: Vec<f32> = lines.iter().map(|line| line.time_secs).collect();
        assert_eq!(times, [1.5, 2.25, 3.125, 4.5, 65., 66., 6000.]);
    }

    #[test]
    fn a_line_with_several_tags_repeats_and_the_result_is_sorted() {
        let lines = parse_lrc("[00:30.00][00:10.00] chorus\n[00:20.00] verse");
        assert_eq!(
            lines,
            [line(10., "chorus"), line(20., "verse"), line(30., "chorus")]
        );
    }

    #[test]
    fn lines_without_a_tag_or_text_and_unknown_tags_are_dropped_or_kept_as_text() {
        let lines = parse_lrc(
            "[ar:Artist]\r\nno tag\r\n[00:05.00]\r\n[00:06.00] text [x] more \r\n[00:07.1234] bad\n\n",
        );
        assert_eq!(lines, [line(6., "text [x] more")]);
    }

    #[test]
    fn an_offset_tag_shifts_every_line_and_never_goes_below_zero() {
        let lines = parse_lrc("[offset:+500]\n[00:00.20] a\n[00:02.00] b");
        assert_eq!(lines, [line(0., "a"), line(1.5, "b")]);
        let lines = parse_lrc("[offset:-1000]\n[00:02.00] b");
        assert_eq!(lines, [line(3., "b")]);
    }

    #[test]
    fn metadata_tags_do_not_reach_the_text_and_stray_angle_brackets_stay() {
        let lines = parse_lrc("[ti:Song]\n[ar:Artist]\n[length:03:10]\n[00:03.00] <not a tag>");
        assert_eq!(lines, [line(3., "<not a tag>")]);
    }

    #[test]
    fn enhanced_lrc_word_tags_become_words_and_the_line_text_is_their_concatenation() {
        let lines = parse_lrc("[00:01.00] <00:01.00>one <00:01.50>two <00:02.25>three");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "one two three");
        assert_eq!(
            lines[0].words,
            [word(1., "one "), word(1.5, "two "), word(2.25, "three")]
        );
    }

    #[test]
    fn text_before_the_first_word_tag_is_a_word_at_the_line_time_and_the_offset_applies() {
        let lines = parse_lrc("[offset:+500]\n[00:02.00] lead <00:02.50>word");
        assert_eq!(lines[0].words, [word(1.5, "lead "), word(2., "word")]);
        assert_eq!(lines[0].text, "lead word");
    }

    #[test]
    fn a_line_repeated_by_several_tags_has_no_word_timing() {
        let lines = parse_lrc("[00:01.00][00:09.00] <00:01.00>a <00:01.50>b");
        assert_eq!(lines, [line(1., "a b"), line(9., "a b")]);
    }

    #[test]
    fn the_active_word_is_the_last_one_that_has_started() {
        let words = [word(1., "a "), word(2., "b")];
        assert_eq!(find_active_word(&words, 0.5), None);
        assert_eq!(find_active_word(&words, 1.), Some(0));
        assert_eq!(find_active_word(&words, 5.), Some(1));
    }

    #[test]
    fn formatted_lines_parse_back_to_the_same_lines() {
        let mut sung = line(61.25, "one two");
        sung.words = vec![word(61.25, "one "), word(62.5, "two")];
        let lines = vec![line(0., "a"), sung, line(3599.999, "c"), line(6000.5, "d")];
        assert_eq!(parse_lrc(&format_lrc(&lines)), lines);
        assert_eq!(format_lrc(&[]), "");
    }

    #[test]
    fn the_active_line_is_the_last_one_that_has_started() {
        let lines = parse_lrc("[00:01.00] a\n[00:05.00] b\n[00:09.00] c");
        assert_eq!(find_active_line(&lines, 0.5), None);
        assert_eq!(find_active_line(&lines, 1.), Some(0));
        assert_eq!(find_active_line(&lines, 8.99), Some(1));
        assert_eq!(find_active_line(&lines, 100.), Some(2));
        assert_eq!(find_active_line(&[], 1.), None);
    }
}
