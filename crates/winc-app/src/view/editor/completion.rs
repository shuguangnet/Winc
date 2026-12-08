//! 代码补全浮窗的绘制：锚定在光标所在行的下方（下方放不下时显示在上方），展示候选种类徽章、名称与说明。

use winc_editor::completion::CompletionKind;

use super::*;
use crate::app::editor::completion::{COMPLETION_MAX_ROWS, COMPLETION_ROW_H};

/// 浮窗内边距（逻辑像素）。
const PAD: f32 = 4.0;
/// 浮窗最小宽度（逻辑像素）。
const MIN_WIDTH: f32 = 280.0;
/// 浮窗最大宽度（逻辑像素）。
const MAX_WIDTH: f32 = 420.0;
/// 浮窗与光标行之间的间距（逻辑像素）。
const GAP: f32 = 3.0;
/// 种类徽章列宽（逻辑像素）。
const BADGE_W: f32 = 38.0;

/// 绘制代码补全浮窗，并将命中区域写入 `app.hits.completion_card` 与 `app.hits.completion_rows`。
pub(in crate::view) fn draw_completion(app: &mut App, frame: &mut Frame<'_>) {
    if app.overlay_area() != app.layout.editor {
        return;
    }
    let Some(state) = app.overlays.completion.as_ref() else {
        return;
    };
    if state.items.is_empty() {
        return;
    }
    if app.editor.active().map(|d| d.id) != Some(state.doc) {
        return;
    }

    let editor = app.layout.editor;
    let line_h = app.fonts.line_height;
    let Some((anchor_x, line_top)) = app
        .anchor_point(state.anchor)
        .filter(|&(_, y)| y >= editor.y && y <= editor.bottom())
    else {
        return;
    };

    let visible_count = COMPLETION_MAX_ROWS.min(state.items.len());
    let start = state
        .scroll
        .min(state.items.len().saturating_sub(visible_count));
    let end = (start + visible_count).min(state.items.len());
    let visible = &state.items[start..end];

    let ui_size = app.fonts.ui;
    let small_size = (ui_size - 1.5).max(10.0);
    let mut content_w = MIN_WIDTH;
    for item in visible {
        let label_w = frame.measure(FontKind::Mono, ui_size, &item.label);
        let detail_w = item
            .detail
            .as_deref()
            .map_or(0.0, |d| frame.measure(FontKind::Ui, small_size, d) + 18.0);
        let row_w = PAD * 2.0 + 10.0 + BADGE_W + 8.0 + label_w + detail_w + 14.0;
        if row_w > content_w {
            content_w = row_w;
        }
    }
    let w = content_w
        .clamp(MIN_WIDTH, MAX_WIDTH)
        .min((editor.w - 16.0).max(160.0));
    let h = visible_count as f32 * COMPLETION_ROW_H + PAD * 2.0;

    let right_limit = editor.right() - SCROLLBAR_HIT - 6.0;
    let x = anchor_x.min(right_limit - w).max(editor.x + 6.0).round();
    let below_y = line_top + line_h + GAP;
    let y = if below_y + h <= editor.bottom() - 4.0 {
        below_y
    } else if line_top - GAP - h >= editor.y + 4.0 {
        line_top - GAP - h
    } else {
        (editor.bottom() - h - 4.0).max(editor.y + 4.0)
    }
    .round();

    let card = Rect::new(x, y, w, h);
    let p = app.palette;
    draw_card(frame, p, card, RADIUS_POPUP, p.popup_bg);

    let mut row_hits = Vec::with_capacity(visible_count);
    let selected = state.selected;
    let hovered = match app.pointer.hover {
        Hover::Completion(i) => Some(i),
        _ => None,
    };

    for (offset, item) in visible.iter().enumerate() {
        let idx = start + offset;
        let row = Rect::new(
            card.x + PAD,
            card.y + PAD + offset as f32 * COMPLETION_ROW_H,
            card.w - PAD * 2.0,
            COMPLETION_ROW_H,
        );
        row_hits.push((row, idx));

        if idx == selected {
            frame.rect_clipped(row, p.selected, RADIUS_ROW, card);
        } else if hovered == Some(idx) {
            frame.rect_clipped(row, p.hover, RADIUS_ROW, card);
        }

        // 左侧种类徽章
        let badge_color = match item.kind {
            CompletionKind::Snippet => p.git_added,
            CompletionKind::Symbol => p.accent,
            CompletionKind::Keyword => p.syntax_keyword,
            CompletionKind::Builtin => p.syntax_builtin,
            CompletionKind::Word => p.text_muted,
        };
        let badge_rect = Rect::new(row.x + 6.0, row.y + 4.0, BADGE_W, row.h - 8.0);
        frame.rect_clipped(badge_rect, badge_color.alpha(0.14), 3.0, row);
        let badge_text = item.kind.badge();
        let bw = frame.measure(FontKind::Ui, small_size, badge_text);
        let bx = badge_rect.x + ((badge_rect.w - bw) * 0.5).max(0.0);
        let baseline = row.y + (row.h + small_size * 0.72) * 0.5;
        frame.text(
            FontKind::Ui,
            small_size,
            bx,
            baseline,
            badge_text,
            badge_color,
            badge_rect,
        );

        // 右侧说明（如片段简介或符号类型）
        let detail_reserved = if let Some(detail) = item.detail.as_deref() {
            let max_detail_w = (row.w * 0.38).min(150.0);
            let dw = frame
                .measure(FontKind::Ui, small_size, detail)
                .min(max_detail_w);
            let dx = row.right() - dw - 8.0;
            let detail_clip = Rect::new(dx, row.y, dw + 4.0, row.h);
            let detail_color = if idx == selected {
                p.text_muted
            } else {
                p.text_dim
            };
            frame.text(
                FontKind::Ui,
                small_size,
                dx,
                baseline,
                detail,
                detail_color,
                detail_clip,
            );
            dw + 16.0
        } else {
            8.0
        };

        // 中间候选项名称
        let label_x = badge_rect.right() + 8.0;
        let label_clip = Rect::new(
            label_x,
            row.y,
            (row.right() - detail_reserved - label_x).max(20.0),
            row.h,
        );
        let label_baseline = row.y + (row.h + ui_size * 0.72) * 0.5;
        frame.text(
            FontKind::Mono,
            ui_size,
            label_x,
            label_baseline,
            &item.label,
            p.text,
            label_clip,
        );
    }

    // 多于一屏时在右侧绘制极细滚动指示条
    if state.items.len() > visible_count {
        let track_h = (card.h - PAD * 2.0).max(8.0);
        let thumb_h = ((visible_count as f32 / state.items.len() as f32) * track_h).max(18.0);
        let max_scroll = (state.items.len() - visible_count).max(1) as f32;
        let thumb_y = card.y + PAD + (state.scroll as f32 / max_scroll) * (track_h - thumb_h);
        let thumb = Rect::new(card.right() - 4.0, thumb_y, 2.5, thumb_h);
        frame.rect_clipped(thumb, p.scrollbar, 1.5, card);
    }

    app.hits.completion_card = Some(card);
    app.hits.completion_rows = row_hits;
}
