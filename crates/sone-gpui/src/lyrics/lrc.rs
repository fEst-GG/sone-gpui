#[derive(Debug, Clone, PartialEq)]
pub struct LrcLine {
    pub time_secs: f32,
    pub text: String,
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

fn read_tag(line: &str) -> Option<Tag> {
    let bytes = line.as_bytes();
    if bytes.first() != Some(&b'[') {
        return None;
    }
    let (minutes, count) = read_digits(bytes, 1, 1, 2)?;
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
    if bytes.get(index) != Some(&b']') {
        return None;
    }
    Some(Tag {
        time_secs: (minutes * 60 + seconds) as f32 + millis as f32 / 1000.,
        len: index + 1,
    })
}

pub fn parse_lrc(subtitles: &str) -> Vec<LrcLine> {
    let mut lines = Vec::new();
    for raw in subtitles.split('\n') {
        let line = raw.trim();
        let mut times = Vec::new();
        let mut text = String::new();
        let mut rest = line;
        while let Some(character) = rest.chars().next() {
            match read_tag(rest) {
                Some(tag) => {
                    times.push(tag.time_secs);
                    rest = &rest[tag.len..];
                }
                None => {
                    text.push(character);
                    rest = &rest[character.len_utf8()..];
                }
            }
        }
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        lines.extend(times.into_iter().map(|time_secs| LrcLine {
            time_secs,
            text: text.to_string(),
        }));
    }
    lines.sort_by(|first, second| first.time_secs.total_cmp(&second.time_secs));
    lines
}

pub fn find_active_line(lines: &[LrcLine], position_secs: f32) -> Option<usize> {
    lines
        .iter()
        .rposition(|line| position_secs >= line.time_secs)
}

#[cfg(test)]
mod tests {
    use super::{find_active_line, parse_lrc, LrcLine};

    fn line(time_secs: f32, text: &str) -> LrcLine {
        LrcLine {
            time_secs,
            text: text.into(),
        }
    }

    #[test]
    fn timestamps_with_one_two_or_three_fraction_digits_and_both_separators_parse() {
        let lines = parse_lrc(
            "[00:01.5] a\n[00:02.25] b\n[00:03.125] c\n[00:04:5] d\n[01:05] e\n[1:06.00] f",
        );
        let times: Vec<f32> = lines.iter().map(|line| line.time_secs).collect();
        assert_eq!(times, [1.5, 2.25, 3.125, 4.5, 65., 66.]);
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
    fn the_active_line_is_the_last_one_that_has_started() {
        let lines = parse_lrc("[00:01.00] a\n[00:05.00] b\n[00:09.00] c");
        assert_eq!(find_active_line(&lines, 0.5), None);
        assert_eq!(find_active_line(&lines, 1.), Some(0));
        assert_eq!(find_active_line(&lines, 8.99), Some(1));
        assert_eq!(find_active_line(&lines, 100.), Some(2));
        assert_eq!(find_active_line(&[], 1.), None);
    }
}
