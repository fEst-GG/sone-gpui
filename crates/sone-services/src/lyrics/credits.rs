use super::LrcLine;

const LABELS: [&str; 41] = [
    "作词",
    "作曲",
    "编曲",
    "词",
    "曲",
    "制作人",
    "制作",
    "监制",
    "出品",
    "出品人",
    "混音",
    "母带",
    "录音",
    "和声",
    "吉他",
    "贝斯",
    "鼓",
    "键盘",
    "弦乐",
    "演唱",
    "op",
    "sp",
    "lyricist",
    "lyrics",
    "composer",
    "arranger",
    "producer",
    "mixing",
    "mix",
    "mastering",
    "master",
    "guitar",
    "bass",
    "drums",
    "keyboards",
    "written by",
    "composed by",
    "arranged by",
    "produced by",
    "mixed by",
    "mastered by",
];

pub(super) fn is_credit(text: &str) -> bool {
    let Some((label, names)) = text.split_once([':', '：']) else {
        return false;
    };
    let label = label.trim().to_lowercase();
    !names.trim().is_empty() && LABELS.contains(&label.as_str())
}

pub(super) fn remove_credits(lines: Vec<LrcLine>) -> Vec<LrcLine> {
    lines
        .into_iter()
        .filter(|line| !is_credit(&line.text))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::is_credit;

    #[test]
    fn credit_lines_are_recognized_with_either_colon_and_any_spacing() {
        for text in [
            "作词 : Bellamy, Matthew James",
            "作曲 : Bellamy, Matthew James",
            "编曲：Muse",
            "制作人:Rich Costey",
            "Composer : Matthew Bellamy",
            "Produced By: Muse",
            "OP : Warner Chappell Music",
        ] {
            assert!(is_credit(text), "{text}");
        }
    }

    #[test]
    fn lyric_lines_with_colons_and_empty_credits_stay() {
        for text in [
            "Hey: look at me",
            "Time: it ticks away",
            "我说：你好",
            "作词 :",
            "no colon at all",
            "Rise up: the bass is loud",
        ] {
            assert!(!is_credit(text), "{text}");
        }
    }
}
