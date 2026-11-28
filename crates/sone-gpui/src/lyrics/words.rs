use gpui_kit::SharedString;
use sone_services::lyrics::LrcLine;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordPiece {
    pub word: usize,
    pub text: SharedString,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordProgress {
    Past,
    Current,
    Upcoming,
}

pub fn read_word_progress(word: usize, active_word: Option<usize>) -> WordProgress {
    match active_word {
        Some(active) if word == active => WordProgress::Current,
        Some(active) if word < active => WordProgress::Past,
        _ => WordProgress::Upcoming,
    }
}

pub fn split_rows(line: &LrcLine, rows: &[SharedString]) -> Option<Vec<Vec<WordPiece>>> {
    let joined: String = line.words.iter().map(|word| word.text.as_str()).collect();
    if line.words.is_empty() || joined != line.text {
        return None;
    }
    let mut word_ends = Vec::with_capacity(line.words.len());
    let mut end = 0;
    for word in &line.words {
        end += word.text.len();
        word_ends.push(end);
    }
    let mut position = 0;
    let mut split = Vec::with_capacity(rows.len());
    for row in rows {
        let start = position + line.text.get(position..)?.find(row.as_ref())?;
        position = start + row.len();
        let mut pieces = Vec::new();
        let mut cursor = start;
        for (word, word_end) in word_ends.iter().enumerate() {
            if *word_end <= cursor {
                continue;
            }
            let piece_end = (*word_end).min(position);
            pieces.push(WordPiece {
                word,
                text: line.text[cursor..piece_end].to_string().into(),
            });
            cursor = piece_end;
            if cursor >= position {
                break;
            }
        }
        split.push(pieces);
    }
    Some(split)
}

#[cfg(test)]
mod tests {
    use gpui_kit::SharedString;
    use sone_services::lyrics::{LrcLine, LrcWord};

    use super::{read_word_progress, split_rows, WordProgress};

    fn make_line(words: &[&str]) -> LrcLine {
        let mut line = LrcLine::new(0., words.concat());
        line.words = words
            .iter()
            .zip(0..)
            .map(|(text, index)| LrcWord {
                time_secs: index as f32,
                text: text.to_string(),
            })
            .collect();
        line
    }

    fn make_rows(rows: &[&str]) -> Vec<SharedString> {
        rows.iter()
            .map(|row| SharedString::from(row.to_string()))
            .collect()
    }

    fn describe(split: &[Vec<super::WordPiece>]) -> Vec<Vec<(usize, String)>> {
        split
            .iter()
            .map(|row| {
                row.iter()
                    .map(|piece| (piece.word, piece.text.to_string()))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn one_row_is_split_into_its_words() {
        let line = make_line(&["one ", "two ", "three"]);
        let split = split_rows(&line, &make_rows(&["one two three"])).unwrap();
        assert_eq!(
            describe(&split),
            [[(0, "one ".into()), (1, "two ".into()), (2, "three".into())]]
        );
    }

    #[test]
    fn a_wrapped_line_puts_each_word_on_the_row_that_holds_it() {
        let line = make_line(&["one ", "two ", "three"]);
        let split = split_rows(&line, &make_rows(&["one two", "three"])).unwrap();
        assert_eq!(
            describe(&split),
            [
                vec![(0, "one ".into()), (1, "two".into())],
                vec![(2, "three".into())]
            ]
        );
    }

    #[test]
    fn a_word_broken_across_rows_appears_on_both() {
        let line = make_line(&["abcdef"]);
        let split = split_rows(&line, &make_rows(&["abc", "def"])).unwrap();
        assert_eq!(
            describe(&split),
            [vec![(0, "abc".into())], vec![(0, "def".into())]]
        );
    }

    #[test]
    fn lines_without_words_or_with_mismatching_text_are_not_split() {
        assert_eq!(
            split_rows(&LrcLine::new(0., "a b"), &make_rows(&["a b"])),
            None
        );
        let mut line = make_line(&["a ", "b"]);
        line.text = "other".into();
        assert_eq!(split_rows(&line, &make_rows(&["other"])), None);
        assert_eq!(split_rows(&make_line(&["a"]), &make_rows(&["zzz"])), None);
    }

    #[test]
    fn a_word_is_sung_before_the_current_one_and_upcoming_after_it() {
        assert_eq!(read_word_progress(0, Some(1)), WordProgress::Past);
        assert_eq!(read_word_progress(1, Some(1)), WordProgress::Current);
        assert_eq!(read_word_progress(2, Some(1)), WordProgress::Upcoming);
        assert_eq!(read_word_progress(0, None), WordProgress::Upcoming);
    }
}
