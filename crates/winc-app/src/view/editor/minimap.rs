//! 编辑区右侧的缩略图：每行代码绘制为一道彩色小块，半透明的滑块标出当前显示的范围。
//!
//! 只绘制缩略图容纳得下的行；文档长于缩略图时，缩略图随滚动位置按比例移动。自动换行时每个显示行
//! 各占一道；按整行断开的长行只读取缩略图范围内的若干段。

use std::collections::HashMap;
use std::ops::ControlFlow;

use winc_core::wrap::{self, Breaks};
use winc_editor::diff_view::{DiffView, LEFT, RIGHT, SideRow};
use winc_syntax::Token;

use super::*;
use crate::app::HunkKind;
use crate::theme::{DIFF_MINIMAP_ROW, MINIMAP_ROW};
use crate::view::diff::line_chars;

/// 普通编辑器缩略图一列字符的宽度（逻辑像素）。
///
/// 取自调参：缩略图可容纳约 90 列代码，长行不会在右边缘整齐截断。
const CELL: f32 = 0.75;
/// 普通编辑器缩略图小块左边留出的空隙（逻辑像素）。
const PAD: f32 = 4.0;
/// 普通编辑器缩略图左缘改动色条的宽度（逻辑像素）。
const EDITOR_DIFF_STRIPE: f32 = 3.0;
/// 差异视图缩略图一列字符的宽度（逻辑像素）：整像素对齐，消除横向亚像素模糊，缩进层级清晰。
const DIFF_CELL: f32 = 1.0;
/// 差异视图缩略图左缘改动色条的宽度（逻辑像素）：紧邻左分隔线，醒目标识新增/删除/修改区间。
const DIFF_STRIPE: f32 = 4.0;
/// 差异视图缩略图代码小块左边留出的空隙（逻辑像素）：1px 分隔线 + 4px 色条 + 3px 呼吸间距。
const DIFF_PAD: f32 = 8.0;
/// 滑块的圆角半径（逻辑像素）。
const SLIDER_RADIUS: f32 = 3.0;
/// 一道小块的高度（逻辑像素），略低于行高，相邻两行之间留出间隙。
const STROKE: f32 = 1.5;
/// 普通编辑器小块的不透明度（0 到 1）。
///
/// 取自调参：比正文淡，缩略图不分散对代码的注意力。
const OPACITY: f32 = 0.75;
/// 普通编辑器注释小块的不透明度（0 到 1）。
///
/// 取自调参：低于 `OPACITY`，使代码与注释易于区分。
const COMMENT_OPACITY: f32 = 0.4;
/// 差异视图缩略图中改动行代码小块的不透明度：高清晰度叠在差异色带上，一眼聚焦改动内容。
const DIFF_CHANGED_OPACITY: f32 = 0.94;
/// 差异视图缩略图中改动行注释小块的不透明度。
const DIFF_CHANGED_COMMENT_OPACITY: f32 = 0.65;
/// 差异视图缩略图中未改动上下文里结构性词法（关键字、函数、类型等）的不透明度：保留代码骨架。
const DIFF_STRUCTURAL_OPACITY: f32 = 0.52;
/// 差异视图缩略图中未改动上下文普通代码的不透明度：适度退后，不与高亮差异色块争抢视觉焦点。
const DIFF_CONTEXT_OPACITY: f32 = 0.34;
/// 差异视图缩略图中未改动上下文注释的不透明度。
const DIFF_CONTEXT_COMMENT_OPACITY: f32 = 0.20;

/// 返回改动种类在缩略图中使用的鲜明语义色（直接取主题原始色，避免经 `DiffShade::mark` 二次稀释）。
fn diff_highlight_color(p: &Palette, kind: HunkKind) -> Color {
    match kind {
        HunkKind::Added => p.git_added,
        HunkKind::Deleted => p.error,
        HunkKind::Modified => p.git_modified,
    }
}

/// 把颜色 `a` 按比例 `t`（0 到 1）向 `b` 混合，保留 `a` 的不透明度。
fn blend(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a,
    }
}

/// 是否为勾勒代码结构骨架的词法类别（关键字、函数、类型、装饰器、标题等）。
fn is_structural(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Keyword
            | TokenKind::Function
            | TokenKind::Type
            | TokenKind::Builtin
            | TokenKind::Decorator
            | TokenKind::Heading
    )
}

/// 绘制缩略图滑块的半透明底色，位于改动色带和代码小块下方。
fn draw_slider_fill(frame: &mut Frame<'_>, area: Rect, slider: Rect, p: &Palette, active: bool) {
    let ink = if p.dark {
        Color::hex(0xFFFFFF)
    } else {
        Color::hex(0x000000)
    };
    let alpha = match (p.dark, active) {
        (true, true) => 0.16,
        (true, false) => 0.09,
        (false, true) => 0.13,
        (false, false) => 0.07,
    };
    frame.rect_clipped(slider, ink.alpha(alpha), SLIDER_RADIUS, area);
}

/// 绘制缩略图滑块上下两道 1px 清晰边界线，叠在色带与代码之上，使当前视口范围一目了然。
fn draw_slider_frame(frame: &mut Frame<'_>, area: Rect, slider: Rect, p: &Palette, active: bool) {
    let edge = if active {
        p.accent.alpha(if p.dark { 0.80 } else { 0.70 })
    } else if p.dark {
        Color::hex(0xFFFFFF).alpha(0.24)
    } else {
        Color::hex(0x000000).alpha(0.20)
    };
    let top = slider.y.round();
    let bottom = (slider.bottom() - 1.0).round();
    frame.rect_clipped(Rect::new(slider.x, top, slider.w, 1.0), edge, 0.0, area);
    if bottom > top {
        frame.rect_clipped(Rect::new(slider.x, bottom, slider.w, 1.0), edge, 0.0, area);
    }
}

/// 在缩略图 `area` 中绘制一段改动高亮：整行铺一层高对比度色带（带上下 1px 锐利边界线），
/// 并在左缘绘制一道满饱和度实色条。
///
/// `y1 <= y0` 时表示该处仅有删除行（占据 0 行高度），绘制一道 2 逻辑像素高的醒目横线与左缘小块，
/// 避免纯删除改动在缩略图中漏掉。
fn draw_hunk_band(
    frame: &mut Frame<'_>,
    area: Rect,
    (y0, y1): (f32, f32),
    color: Color,
    dark: bool,
    (row_h, stripe_x, stripe_w, band_alpha): (f32, f32, f32, f32),
) {
    let band_w = (area.right() - stripe_x).max(0.0);
    if y1 > y0 {
        let top = y0.round();
        let h = (y1.round() - top).max(row_h);
        frame.rect_clipped(
            Rect::new(stripe_x, top, band_w, h),
            color.alpha(band_alpha),
            0.0,
            area,
        );
        let edge_alpha = if dark { 0.68 } else { 0.55 };
        frame.rect_clipped(
            Rect::new(stripe_x, top, band_w, 1.0),
            color.alpha(edge_alpha),
            0.0,
            area,
        );
        if h > 2.0 {
            frame.rect_clipped(
                Rect::new(stripe_x, top + h - 1.0, band_w, 1.0),
                color.alpha(edge_alpha),
                0.0,
                area,
            );
        }
        frame.rect_clipped(Rect::new(stripe_x, top, stripe_w, h), color, 0.0, area);
    } else {
        let mid = y0.round();
        frame.rect_clipped(
            Rect::new(stripe_x, mid - 1.0, band_w, 2.0),
            color.alpha(if dark { 0.90 } else { 0.85 }),
            0.0,
            area,
        );
        frame.rect_clipped(
            Rect::new(stripe_x, mid - 2.0, stripe_w, 4.0),
            color,
            0.0,
            area,
        );
    }
}

/// 绘制差异视图缩略图中折叠的未改动区段分隔带：整行淡底配合居中虚线，清楚标识被折叠的代码间隔。
fn draw_fold_divider(frame: &mut Frame<'_>, area: Rect, y: f32, p: &Palette) {
    let top = y.round();
    if top + DIFF_MINIMAP_ROW <= area.y || top >= area.bottom() {
        return;
    }
    let fill = p.text_dim.alpha(if p.dark { 0.14 } else { 0.10 });
    frame.rect_clipped(
        Rect::new(area.x + 1.0, top, (area.w - 1.0).max(0.0), DIFF_MINIMAP_ROW),
        fill,
        0.0,
        area,
    );
    let dash_color = p.text_dim.alpha(if p.dark { 0.58 } else { 0.48 });
    let mut x = area.x + DIFF_PAD;
    let right = area.right() - 4.0;
    while x < right {
        let w = (right - x).min(4.0);
        frame.rect_clipped(Rect::new(x, top + 1.0, w, 1.0), dash_color, 0.0, area);
        x += 7.0;
    }
}

/// 缩略图中各行的小块，跨帧复用。
///
/// 缩略图同时显示数百行，相邻两帧通常只相差数行。不换行时按行号缓存，每帧只读取并着色
/// 新进入范围的行；文档、版本或显示条件（[`RowsKey`]）变化时全部失效。
#[derive(Default)]
pub(crate) struct MinimapRows {
    key: Option<RowsKey>,
    rows: HashMap<usize, CachedRow>,
}

/// [`MinimapRows`] 的有效条件：（文档，版本号，列数，Tab 宽度，语言的标识）。
type RowsKey = (winc_editor::DocumentId, u64, usize, usize, &'static str);

/// 缓存的一行：行首与下一行行首的高亮状态，以及各小块的（起始列，结束列，类别）。
struct CachedRow {
    state: LineState,
    next: LineState,
    strokes: Vec<(u16, u16, TokenKind)>,
}

/// [`MinimapRows`] 最多缓存的行数（行）；超出时全部清空。
///
/// 远大于缩略图可同时显示的行数（按 [`MINIMAP_ROW`] 计，2000 逻辑像素高时为 1000 行），
/// 连续滚动时不会反复清空。
const ROWS_MAX: usize = 4096;

/// 绘制缩略图；当前布局没有缩略图时不执行任何操作。
///
/// # Panics
///
/// `index` 超出 `documents` 的范围时 panic。
pub(super) fn draw_minimap(app: &mut App, frame: &mut Frame<'_>, index: usize) {
    let area = app.layout.minimap;
    if area.w <= 0.0 || area.h <= 0.0 {
        return;
    }
    let p = app.palette;
    let (first, slider, active) = app.minimap_view();
    let shown = (area.h / MINIMAP_ROW).ceil() as usize;
    let tab_width = app.editor.documents[index].tab_width(app.editor.tab_width);
    let doc = &app.editor.documents[index];
    let segments: Vec<_> = doc
        .folds()
        .segments(first, shown, doc.text().line_count())
        .into_iter()
        .collect();
    let language = doc.highlighter.language();

    draw_slider_fill(frame, area, slider, p, active);

    // 行号先相减再转为 `f32`：超过 2²⁴ 的行号 `f32` 无法逐一表示。
    let row_y = |row: usize| area.y + (row as f64 - first as f64) as f32 * MINIMAP_ROW;

    // Git 改动高亮绘制在滑块之上、代码小块下方，滑块内外均能清楚辨认修改位置。
    let hunks = if app.merge_panes_placed() {
        Default::default()
    } else {
        app.git.changes.hunks(doc.id)
    };
    let editor_band_alpha = if p.dark { 0.36 } else { 0.28 };
    for hunk in hunks.iter() {
        let rows = ruler_rows(doc, hunk);
        let y0 = row_y(rows.start);
        let y1 = if rows.is_empty() { y0 } else { row_y(rows.end) };
        if y1 + 2.0 < area.y || y0 - 2.0 >= area.bottom() {
            continue;
        }
        draw_hunk_band(
            frame,
            area,
            (y0, y1),
            diff_highlight_color(p, HunkKind::of(hunk)),
            p.dark,
            (MINIMAP_ROW, area.x, EDITOR_DIFF_STRIPE, editor_band_alpha),
        );
    }

    // 光标所在行的底色绘制在代码下方，标出光标的位置。
    let caret = doc.row_of(doc.text().line_of(doc.selection.head));
    let caret = Rect::new(area.x, row_y(caret), area.w, STROKE);
    frame.rect_clipped(caret, p.accent.alpha(p.accent.a * 0.5), 0.0, area);

    let columns = ((area.w - PAD) / CELL) as usize;
    // 大文件不换行时每行只读取 `columns` 列所需的字节（每个字符至少 1 列、最多 4 字节）。
    // 缩略图同时显示数百行，在每行约 1 MB 的文件中按 `MAX_LINE_BYTES` 读取，实测约占一帧的
    // 七成（约 15 ms）。普通文档仍读取 `MAX_LINE_BYTES`，使高亮状态的顺推与编辑区一致。
    let cap = if doc.is_large() && !doc.is_wrapping() {
        (columns + 1) * 4
    } else {
        MAX_LINE_BYTES
    };
    let (mut chars, mut tokens) = (Vec::new(), Vec::new());
    let stroke = |frame: &mut Frame<'_>, y: f32, cells: std::ops::Range<usize>, kind| {
        let color = p.token(kind);
        let rect = Rect::new(
            area.x + PAD + cells.start as f32 * CELL,
            y,
            cells.len() as f32 * CELL,
            STROKE,
        );
        let opacity = if kind == TokenKind::Comment {
            COMMENT_OPACITY
        } else {
            OPACITY
        };
        frame.rect_clipped(rect, color.alpha(color.a * opacity), 0.0, area);
    };

    // 不换行时每行一道，按行缓存。
    if !doc.is_wrapping() {
        let mut cache = app.caches.minimap_rows.borrow_mut();
        let key = (doc.id, doc.revision, columns, tab_width, language.id);
        if cache.key != Some(key) || cache.rows.len() > ROWS_MAX {
            cache.key = Some(key);
            cache.rows.clear();
        }
        for range in &segments {
            let mut state = LineState::Normal;
            for line in range.clone() {
                let y = row_y(doc.row_of(line));
                if y >= area.bottom() {
                    break;
                }
                // 不额外推算高亮：已推算出的行首状态直接采用，其余的行由上一行顺推。
                state = doc.known_highlight_state(line).unwrap_or(state);
                if cache.rows.get(&line).is_none_or(|row| row.state != state) {
                    let content = doc.text().line_prefix(line, cap);
                    chars.clear();
                    chars.extend(content.slice().chars().take(MAX_LINE_CHARS + 1));
                    // 超过 `MAX_LINE_CHARS` 个字符或只读取了前若干列（见 `cap`）的行
                    // 不改变下一行的状态，只需着色缩略图显示的列。
                    let cut = cap < MAX_LINE_BYTES && chars.len() > columns;
                    let long = cut || chars.len() > MAX_LINE_CHARS;
                    chars.truncate(if long { columns } else { MAX_LINE_CHARS });
                    let next =
                        app.highlight_cached(doc, line, language, &chars, state, &mut tokens);
                    let mut row = CachedRow {
                        state,
                        next: if long { state } else { next },
                        strokes: Vec::new(),
                    };
                    let whole = (0..chars.len(), 0);
                    strokes(
                        (&chars, &tokens),
                        whole,
                        tab_width,
                        columns,
                        |cells, kind| {
                            row.strokes
                                .push((cells.start as u16, cells.end as u16, kind));
                        },
                    );
                    cache.rows.insert(line, row);
                }
                let row = &cache.rows[&line];
                state = row.next;
                if y + STROKE > area.y {
                    for &(from, to, kind) in &row.strokes {
                        stroke(frame, y, usize::from(from)..usize::from(to), kind);
                    }
                }
            }
        }
        draw_slider_frame(frame, area, slider, p, active);
        return;
    }

    for range in &segments {
        let mut state = LineState::Normal;
        doc.text()
            .visit_lines(range.start, cap, |line, _, content| {
                let top = doc.row_of(line);
                if line >= range.end || row_y(top) >= area.bottom() {
                    return ControlFlow::Break(());
                }
                chars.clear();
                chars.extend(content.chars().take(MAX_LINE_CHARS + 1));
                // 不额外推算高亮：已推算出的行首状态直接采用，其余的行由上一行顺推。
                // 超过 `MAX_LINE_CHARS` 个字符或没有读到行尾的行不改变下一行开头的状态。
                let long = chars.len() > MAX_LINE_CHARS || content.len() + 3 >= cap;
                chars.truncate(MAX_LINE_CHARS);
                state = doc.known_highlight_state(line).unwrap_or(state);
                let next = app.highlight_cached(doc, line, language, &chars, state, &mut tokens);
                if !long {
                    state = next;
                }
                // 按整行断开且 `content` 超出默认显示的部分时，只取缩略图范围内的行内窗口；
                // 着色只覆盖前 `MAX_LINE_CHARS` 个字符，其后按普通文本绘制。
                let rows = doc.rows_of(line);
                let window = (rows > 1 && exceeds_head(content))
                    .then(|| {
                        let from = first.saturating_sub(top).min(rows - 1);
                        let to = (first + shown).saturating_sub(top).min(rows);
                        doc.line_window(line, from..to)
                    })
                    .flatten();
                let (shown_chars, breaks) = match &window {
                    Some(w) => (&w.chars[..], w.breaks.clone()),
                    None => (&chars[..], fit_breaks(doc.line_breaks(line), chars.len())),
                };
                let (first_part, first_col) = window.as_deref().map_or((0, 0), |w| (w.part, w.col));
                if first_col > 0 {
                    tokens.retain_mut(|token| {
                        token.start = token.start.saturating_sub(first_col);
                        token.end = token.end.saturating_sub(first_col);
                        token.end > 0
                    });
                }
                for part in 0..breaks.rows() {
                    let y = row_y(top + first_part + part);
                    if y + STROKE <= area.y {
                        continue;
                    }
                    if y >= area.bottom() {
                        break;
                    }
                    let len = shown_chars.len();
                    let range = breaks.range(part, len);
                    let segment = (range.start..range.end.min(len), breaks.indent_of(part));
                    strokes(
                        (shown_chars, &tokens),
                        segment,
                        tab_width,
                        columns,
                        |cells, kind| stroke(frame, y, cells, kind),
                    );
                }
                ControlFlow::Continue(())
            });
    }
    draw_slider_frame(frame, area, slider, p, active);
}

/// 把一个显示行切分为连续的小块，对每块调用 `f(列范围, 类别)`：空白不绘制，同一类别的相邻字符
/// 合并为一块；只处理前 `columns` 列。
///
/// `line` 是整行的字符和词法单元，`segment` 是该显示行的字符范围和缩进（列）。
fn strokes(
    (chars, tokens): (&[char], &[Token]),
    (range, indent): (std::ops::Range<usize>, usize),
    tab_width: usize,
    columns: usize,
    mut f: impl FnMut(std::ops::Range<usize>, TokenKind),
) {
    let mut run: Option<(std::ops::Range<usize>, TokenKind)> = None;
    let (mut cell, mut next) = (indent, 0);
    for (i, &c) in chars.iter().enumerate().take(range.end).skip(range.start) {
        if cell >= columns {
            break;
        }
        while next < tokens.len() && tokens[next].end <= i {
            next += 1;
        }
        let kind = tokens
            .get(next)
            .filter(|token| token.start <= i)
            .map_or(TokenKind::Text, |token| token.kind);
        let width = match c {
            '\t' => tab_width.max(1) - cell % tab_width.max(1),
            c if c.is_ascii() => 1,
            _ => 2,
        };
        let blank = c.is_whitespace();
        match &mut run {
            Some((cells, same)) if !blank && *same == kind && cells.end == cell => {
                cells.end = cell + width;
            }
            _ => {
                if let Some((cells, kind)) = run.take() {
                    f(cells, kind);
                }
                if !blank {
                    run = Some((cell..cell + width, kind));
                }
            }
        }
        cell += width;
    }
    if let Some((cells, kind)) = run {
        f(cells.start..cells.end.min(columns), kind);
    }
}

/// 色带上下各留一行余量，沿用像素坐标判定边界。返回全局序号，供色带、焦点和代码行共用。
fn visible_diff_hunks(view: &DiffView, area: Rect, pos_y: impl Fn(f64) -> f32) -> Range<usize> {
    let start = view.partition_hunks(|span| pos_y(span.end) + DIFF_MINIMAP_ROW < area.y);
    let end = view.partition_hunks(|span| pos_y(span.start) - DIFF_MINIMAP_ROW < area.bottom());
    start..end
}

/// 绘制差异标签右侧的缩略图：按滚动坐标高亮每处新增、修改与删除区间，并在其上绘制分层的代码小块。
///
/// 采用更疏朗的 3px 行高与 1px 整像素列宽以消除亚像素糊成一团的问题；未改动上下文退后显示
/// （保留关键字/函数等代码骨架），改动行叠在高对比度色带上清晰呈现，折叠的未改动区段以虚线带
/// 标出结构间隔。
///
/// 当前布局没有缩略图时不执行任何操作。`(first, slider, active)` 由调用方在取出 `DiffView`
/// 之前通过 [`App::minimap_view`] 计算，与点击、拖动缩略图保持完全一致的坐标。
pub(in crate::view) fn draw_diff_minimap(
    app: &App,
    frame: &mut Frame<'_>,
    view: &DiffView,
    index: usize,
    (first, slider, active): (usize, Rect, bool),
) {
    let area = app.layout.minimap;
    if area.w <= 0.0 || area.h <= 0.0 {
        return;
    }
    let p = app.palette;
    // 轻微沉底表面 + 左侧 1px 边线，把差异缩略图与右侧代码栏干净拉开。
    let rail_tint = Color::hex(0x000000).alpha(if p.dark { 0.16 } else { 0.025 });
    frame.rect_clipped(area, rail_tint, 0.0, area);
    frame.rect_clipped(Rect::new(area.x, area.y, 1.0, area.h), p.border, 0.0, area);

    draw_slider_fill(frame, area, slider, p, active);

    let pos_y = |pos: f64| area.y + (pos - first as f64) as f32 * DIFF_MINIMAP_ROW;
    let stripe_x = area.x + 1.0;
    let band_alpha = if p.dark { 0.42 } else { 0.34 };

    // 标出每处改动：单栏修改先红（删除）后绿（新增），并排按改动种类着色；跳转聚焦的一处左缘标强调色。
    let visible = visible_diff_hunks(view, area, pos_y);
    let unified = view.is_unified();
    for h in visible.clone() {
        let hunk = &view.hunks[h];
        let span = view.hunk_span(h);
        let (y0, y1) = (pos_y(span.start), pos_y(span.end));
        let metrics = (DIFF_MINIMAP_ROW, stripe_x, DIFF_STRIPE, band_alpha);
        if unified && HunkKind::of(hunk) == HunkKind::Modified {
            let old_rows = view.hunk_rows[LEFT][h].len() as f64;
            let y_mid = pos_y(span.start + old_rows);
            if y_mid > y0 {
                draw_hunk_band(frame, area, (y0, y_mid), p.error, p.dark, metrics);
            }
            if y1 > y_mid {
                draw_hunk_band(frame, area, (y_mid, y1), p.git_added, p.dark, metrics);
            }
        } else {
            let color = diff_highlight_color(p, HunkKind::of(hunk));
            draw_hunk_band(frame, area, (y0, y1), color, p.dark, metrics);
        }
        if view.focus.is_some_and(|(focus, _)| focus == h) {
            let top = y0.round();
            let h_px = (y1.round() - top).max(DIFF_MINIMAP_ROW);
            frame.rect_clipped(
                Rect::new(stripe_x, top, DIFF_STRIPE, h_px),
                p.accent,
                0.0,
                area,
            );
            frame.rect_clipped(
                Rect::new(area.right() - 2.0, top, 2.0, h_px),
                p.accent,
                0.0,
                area,
            );
        }
    }

    let total = view.scroll_rows();
    let shown = (area.h / DIFF_MINIMAP_ROW).ceil() as usize;
    let end = (first + shown).min(total);
    if first >= end {
        draw_slider_frame(frame, area, slider, p, active);
        return;
    }

    let columns = ((area.w - DIFF_PAD - 2.0).max(0.0) / DIFF_CELL) as usize;
    let tab_width = app.editor.documents[index].tab_width(app.editor.tab_width);
    let view_wrap = view.wrap();
    // 色带的余量不参与行着色；只在越过当前段时读取下一段的范围。
    let mut spans = visible.map(|h| (h, view.hunk_span(h))).peekable();

    let mut chars = Vec::with_capacity(128);
    let mut tokens = Vec::with_capacity(32);
    let mut loaded: Option<(usize, usize)> = None;
    let mut breaks = Breaks::default();
    let mut states = [LineState::Normal; 2];

    for pos in first..end {
        let y = pos_y(pos as f64);
        if y >= area.bottom() {
            break;
        }
        let pos_f = pos as f64;
        while spans.peek().is_some_and(|(_, span)| span.end <= pos_f) {
            spans.next();
        }
        let hunk = spans.peek().filter(|(_, span)| span.start < pos_f + 1.0);
        let target = if unified {
            view.unified_row(pos)
        } else {
            let deleted_only = hunk.is_some_and(|(h, _)| view.hunk_rows[RIGHT][*h].is_empty());
            if deleted_only {
                let row = view.row_at(LEFT, pos_f).floor() as usize;
                (row < view.rows[LEFT].len()).then_some((LEFT, row))
            } else {
                let r = view.row_at(RIGHT, pos_f).floor() as usize;
                if r < view.rows[RIGHT].len() {
                    Some((RIGHT, r))
                } else {
                    let l = view.row_at(LEFT, pos_f).floor() as usize;
                    (l < view.rows[LEFT].len()).then_some((LEFT, l))
                }
            }
        };
        let Some((side, row)) = target else {
            continue;
        };
        let (line, part) = match view.rows[side].get(row) {
            Some(SideRow::Fold { .. }) => {
                draw_fold_divider(frame, area, y, p);
                continue;
            }
            Some(&SideRow::Line { line, part, .. }) => (line, part),
            None => continue,
        };
        if loaded != Some((side, line)) {
            loaded = Some((side, line));
            let text_side = view.side(side);
            line_chars(text_side, line, &mut chars);
            breaks = match view_wrap {
                Some((width, tab)) => wrap::breaks(&chars, width, tab),
                None => Breaks::default(),
            };
            if breaks.starts.is_empty() && chars.len() > columns {
                chars.truncate(columns);
            }
            let state = text_side
                .highlighter
                .known_state(line)
                .unwrap_or(states[side]);
            let language = text_side.highlighter.language();
            tokens.clear();
            let next = winc_syntax::highlight_line(language, &chars, state, &mut tokens, &mut 0);
            states[side] = next;
        }
        let y_bar = y.round() + 0.5;
        if y_bar + STROKE <= area.y {
            continue;
        }
        let part = part.min(breaks.rows().saturating_sub(1));
        let range = breaks.range(part, chars.len());
        let segment = (
            range.start..range.end.min(chars.len()),
            breaks.indent_of(part),
        );
        strokes(
            (&chars, &tokens),
            segment,
            tab_width,
            columns,
            |cells, kind| {
                let raw = p.token(kind);
                let (color, opacity) = if hunk.is_some() {
                    let op = if kind == TokenKind::Comment {
                        DIFF_CHANGED_COMMENT_OPACITY
                    } else {
                        DIFF_CHANGED_OPACITY
                    };
                    (raw, op)
                } else if kind == TokenKind::Comment {
                    (p.text_muted, DIFF_CONTEXT_COMMENT_OPACITY)
                } else if is_structural(kind) {
                    (raw, DIFF_STRUCTURAL_OPACITY)
                } else {
                    (blend(raw, p.text_muted, 0.4), DIFF_CONTEXT_OPACITY)
                };
                let rect = Rect::new(
                    (area.x + DIFF_PAD + cells.start as f32 * DIFF_CELL).round(),
                    y_bar,
                    (cells.len() as f32 * DIFF_CELL).max(1.0),
                    STROKE,
                );
                frame.rect_clipped(rect, color.alpha(color.a * opacity), 0.0, area);
            },
        );
    }
    draw_slider_frame(frame, area, slider, p, active);
}

#[cfg(test)]
mod tests;
