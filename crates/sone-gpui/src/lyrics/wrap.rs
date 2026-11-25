use gpui_kit::*;

pub fn wrap_rows(
    text: &str,
    font: &Font,
    size: Pixels,
    width: Pixels,
    cx: &App,
) -> Vec<SharedString> {
    let mut wrapper = cx.text_system().line_wrapper(font.clone(), size);
    let fragments = [LineFragment::text(text)];
    let mut rows = Vec::new();
    let mut start = 0;
    for boundary in wrapper.wrap_line(&fragments, width, IndentAdjustment::NoIndent) {
        rows.push(&text[start..boundary.ix]);
        start = boundary.ix;
    }
    rows.push(&text[start..]);
    rows.into_iter()
        .map(str::trim_end)
        .filter(|row| !row.is_empty())
        .map(|row| SharedString::from(row.to_string()))
        .collect()
}
