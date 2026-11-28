use super::{LrcLine, LrcWord};

fn read_numbers(text: &str, count: usize) -> Option<Vec<u32>> {
    let numbers: Vec<u32> = text
        .split(',')
        .map(|part| part.trim().parse().ok())
        .collect::<Option<_>>()?;
    (numbers.len() >= count).then_some(numbers)
}

fn read_words(body: &str) -> Vec<LrcWord> {
    let mut words = Vec::new();
    let mut rest = body;
    while let Some(open) = rest.find('(') {
        let Some(close) = rest[open..].find(')') else {
            break;
        };
        let numbers = read_numbers(&rest[open + 1..open + close], 3);
        let after = &rest[open + close + 1..];
        let next = after.find('(').unwrap_or(after.len());
        if let Some(numbers) = numbers.filter(|_| !after[..next].is_empty()) {
            words.push(LrcWord {
                time_secs: numbers[0] as f32 / 1000.,
                text: after[..next].to_string(),
            });
        }
        rest = &after[next..];
    }
    words
}

pub(super) fn parse_yrc(yrc: &str) -> Vec<LrcLine> {
    let mut lines = Vec::new();
    for raw in yrc.lines() {
        let Some(header) = raw.trim().strip_prefix('[') else {
            continue;
        };
        let Some((header, body)) = header.split_once(']') else {
            continue;
        };
        let Some(numbers) = read_numbers(header, 2) else {
            continue;
        };
        let mut words = read_words(body);
        if let Some(first) = words.first_mut() {
            first.text = first.text.trim_start().to_string();
        }
        if let Some(last) = words.last_mut() {
            last.text = last.text.trim_end().to_string();
        }
        words.retain(|word| !word.text.is_empty());
        if words.is_empty() {
            continue;
        }
        lines.push(LrcLine {
            time_secs: numbers[0] as f32 / 1000.,
            text: words.iter().map(|word| word.text.as_str()).collect(),
            words,
        });
    }
    lines.sort_by(|first, second| first.time_secs.total_cmp(&second.time_secs));
    lines
}

#[cfg(test)]
mod tests {
    use super::parse_yrc;

    #[test]
    fn word_timed_lines_become_lines_with_words_and_credit_lines_are_skipped() {
        let yrc = concat!(
            "{\"t\":0,\"c\":[{\"tx\":\"Lyricist: \"}]}\n",
            "[1000,2000](1000,500,0)one (1500,500,0)two (2000,1000,0)three\n",
            "[5000,1000](5000,1000,0)终\n",
        );
        let lines = parse_yrc(yrc);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_secs, 1.);
        assert_eq!(lines[0].text, "one two three");
        let times: Vec<f32> = lines[0].words.iter().map(|word| word.time_secs).collect();
        assert_eq!(times, [1., 1.5, 2.]);
        assert_eq!(lines[0].words[0].text, "one ");
        assert_eq!(lines[1].text, "终");
    }

    #[test]
    fn broken_lines_are_dropped() {
        assert!(parse_yrc("[bad](1,2,0)x\n[1,2]no words\n(1,2,0)orphan\n").is_empty());
    }
}
