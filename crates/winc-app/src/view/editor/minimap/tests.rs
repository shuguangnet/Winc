//! `minimap` 的测试：显示行切块与差异缩略图的可见范围。

use super::*;

#[test]
fn blanks_split_strokes_and_wide_text_counts_double() {
    let chars: Vec<char> = "\tab  中".chars().collect();
    let mut cells = Vec::new();
    let whole = 0..chars.len();
    strokes((&chars, &[]), (whole, 0), 4, 80, |range, _| {
        cells.push(range)
    });
    assert_eq!(cells, [4..6, 8..10]);

    // 折行后的一段从自己的缩进开始，只取这一段的字符。
    let mut cells = Vec::new();
    strokes((&chars, &[]), (2..3, 6), 4, 80, |range, _| {
        cells.push(range)
    });
    assert_eq!(cells, vec![6..7]);

    // 超出缩略图宽度的部分不画。
    let mut cells = Vec::new();
    strokes((&['x'; 100], &[]), (0..100, 0), 4, 10, |range, _| {
        cells.push(range)
    });
    assert_eq!(cells, vec![0..10]);
}

fn diff_view(old: &str, new: &str) -> DiffView {
    use winc_editor::diff_view::DiffSide;

    let language = winc_syntax::detect("sample.rs");
    DiffView::new(
        DiffSide::new("old", old, None, language),
        DiffSide::new("new", new, None, language),
    )
}

#[test]
fn visible_hunks_match_full_scan_at_both_edges() {
    fn check(view: &DiffView) {
        for first in 0..=view.scroll_rows() + 2 {
            for height in [1.0, 3.0, 6.25, 30.0] {
                let area = Rect::new(0.0, 7.5, 64.0, height);
                let y = |pos: f64| area.y + (pos - first as f64) as f32 * DIFF_MINIMAP_ROW;
                // 原来的全量裁剪：上方恰好相隔一行仍保留，下方恰好相隔一行则排除。
                let expected = (0..view.hunks.len()).filter(|&h| {
                    let span = view.hunk_span(h);
                    y(span.end) + DIFF_MINIMAP_ROW >= area.y
                        && y(span.start) - DIFF_MINIMAP_ROW < area.bottom()
                });
                let actual = visible_diff_hunks(view, area, y);
                assert!(actual.eq(expected), "first={first}, height={height}");
            }
        }
    }

    check(&diff_view("same", "same"));
    let gap: String = (0..20).map(|i| format!("line {i}\n")).collect();
    let mut view = diff_view(
        &format!("old\n{gap}deleted long line\nremoved\nlast\n"),
        &format!("new\n{gap}last\nadded\n"),
    );
    assert_eq!(view.hunks.len(), 3);
    for unified in [false, true] {
        view.set_unified(unified);
        for collapse in [false, true] {
            view.set_collapse(collapse, 0);
            for wrap in [None, Some((6, 4))] {
                view.set_wrap(wrap);
                check(&view);
            }
        }
    }
}

#[test]
fn locating_hunks_near_the_end_takes_logarithmic_probes() {
    let old: String = (0..512).map(|i| format!("line {i}\n")).collect();
    let new: String = (0..512).map(|i| format!("added {i}\nline {i}\n")).collect();
    let view = diff_view(&old, &new);
    assert_eq!(view.hunks.len(), 512);
    let probes = std::cell::Cell::new(0);
    let area = Rect::new(0.0, 0.0, 64.0, 3.0 * DIFF_MINIMAP_ROW);
    let visible = visible_diff_hunks(&view, area, |pos| {
        probes.set(probes.get() + 1);
        (pos - 1020.0) as f32 * DIFF_MINIMAP_ROW
    });
    assert_eq!(visible, 509..512);
    assert!(probes.get() <= 24, "{} probes", probes.get());
}

#[test]
fn scrolling_into_a_focused_deletion_preserves_both_stripes_and_code() {
    let mut view = diff_view("old\na\nb\nc\ndel1\ndel2\ndel3\nz\n", "new\na\nb\nc\nz\n");
    let mut app = App::new(
        Default::default(),
        None,
        crate::bench::Bench::from_env(),
        Default::default(),
    );
    let index = app.editor.new_untitled();
    let area = Rect::new(0.0, 0.0, 64.0, 48.0);
    app.layout.minimap = area;
    let mut renderer =
        winc_render::Renderer::offscreen(area.w, area.h, 1.0, Color::hex(0), None, None).unwrap();
    let mut paint = |view: &DiffView, first: usize| {
        renderer.draw(|frame| {
            draw_diff_minimap(&app, frame, view, index, (first, Rect::default(), false))
        });
        renderer.image().unwrap().pixels.clone()
    };
    for unified in [false, true] {
        view.set_unified(unified);
        let first = view.hunk_span(1).start as usize + 1;
        view.focus = Some((1, first as f64));
        let full = paint(&view, 0);
        let scrolled = paint(&view, first);
        // 从删除段中间开始绘制，剩余两行删除和随后一行上下文应与整图裁剪逐像素一致。
        let width = area.w as usize;
        let row = DIFF_MINIMAP_ROW as usize * width;
        assert_eq!(&scrolled[..3 * row], &full[first * row..(first + 3) * row]);
        // 焦点移到屏幕外的第 0 段，左右强调色均应消失，左侧删除文本仍在。
        view.focus = Some((0, 0.0));
        let unfocused = paint(&view, first);
        let focused = &scrolled[width..2 * width];
        let plain = &unfocused[width..2 * width];
        assert_ne!(focused[2], plain[2]);
        assert_ne!(focused[width - 1], plain[width - 1]);
        assert_ne!(plain[DIFF_PAD as usize + 2], plain[width / 2]);
    }
}
