//! Where the split panes of the shown group go in the page area (logical px).
use lepton::split::{dividers, pane_rects, Board, Divider, Rect, GAP};
use lepton::tabs::TabId;

/// The panes on screen: the active tab's group, or the active tab filling `area`.
pub fn place(board: &Board, active: TabId, area: Rect) -> Vec<(TabId, Rect)> {
    match board.group_of(active) {
        Some(g) => pane_rects(&g.root, area, GAP),
        None => vec![(active, area)],
    }
}

/// The dividers of the active tab's group (none when it isn't split).
pub fn lines(board: &Board, active: TabId, area: Rect) -> Vec<Divider> {
    board.group_of(active).map(|g| dividers(&g.root, area, GAP)).unwrap_or_default()
}

/// The chrome's holes (`[x, y, w, h, corner radius]` in page-area coordinates) that touch `pane`,
/// moved into the pane's own coordinates.
pub fn holes_for(pane: Rect, holes: &[[f32; 5]]) -> Vec<[f32; 5]> {
    holes
        .iter()
        .filter(|[x, y, w, h, _]| *x < pane.x + pane.w && pane.x < x + w && *y < pane.y + pane.h && pane.y < y + h)
        .map(|[x, y, w, h, r]| [x - pane.x, y - pane.y, *w, *h, *r])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lepton::split::{Side, SplitMode};

    const AREA: Rect = Rect { x: 0., y: 0., w: 1006., h: 600. };

    #[test]
    fn single_tab_fills_area() {
        assert_eq!(place(&Board::default(), 7, AREA), vec![(7, AREA)]);
        assert!(lines(&Board::default(), 7, AREA).is_empty());
    }

    #[test]
    fn group_shows_all_panes() {
        let mut b = Board::default();
        b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
        let p = place(&b, 2, AREA);
        assert_eq!(p.iter().map(|x| x.0).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(lines(&b, 1, AREA).len(), 1);
    }

    #[test]
    fn holes_clipped_per_pane() {
        let hole = [[0., 0., 300., 40., 8.]];
        let left = Rect { x: 0., y: 0., w: 500., h: 600. };
        let right = Rect { x: 506., y: 0., w: 500., h: 600. };
        assert_eq!(holes_for(left, &hole), vec![[0., 0., 300., 40., 8.]]);
        assert!(holes_for(right, &hole).is_empty());
        assert_eq!(holes_for(right, &[[600., 10., 50., 50., 0.]]), vec![[94., 10., 50., 50., 0.]]);
    }
}
