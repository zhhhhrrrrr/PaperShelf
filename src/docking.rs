use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Zone {
    Left,
    Right,
    Top,
    Bottom,
    Center,
}
impl Zone {
    pub fn at(x: f32, y: f32) -> Self {
        let (x, y) = (x - 0.5, y - 0.5);
        if x.abs().max(y.abs()) <= 0.22 {
            Self::Center
        } else if y.abs() > x.abs() {
            if y < 0. { Self::Top } else { Self::Bottom }
        } else if x < 0. {
            Self::Left
        } else {
            Self::Right
        }
    }
    pub fn vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
    pub fn before(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Ghost {
    area: [f32; 4],
    pub(super) label: &'static str,
}

fn region(w: f32, h: f32, vertical: bool, first: bool, ratio: f32) -> [f32; 4] {
    let size = (if vertical { h } else { w }) - 6.;
    let a = size * ratio;
    let (pos, len) = if first { (0., a) } else { (a + 6., size - a) };
    if vertical {
        [0., pos, w, len]
    } else {
        [pos, 0., len, h]
    }
}
impl Shelf {
    fn preview(&self, drag: usize, x: f32, y: f32, w: f32, h: f32) -> Option<Ghost> {
        if x < 0. || y < 0. || x >= w || y >= h {
            return None;
        }
        let a = self.active?;
        let (target, rect) = if let Some(b) = self.right {
            let pos = if self.stacked { y } else { x };
            let boundary = ((if self.stacked { h } else { w }) - 6.) * self.split;
            if (boundary..boundary + 6.).contains(&pos) {
                return None;
            }
            let first = pos < boundary;
            (
                if first { a } else { b },
                region(w, h, self.stacked, first, self.split),
            )
        } else {
            (a, [0., 0., w, h])
        };
        if target == drag {
            return None;
        }
        let zone = Zone::at((x - rect[0]) / rect[2], (y - rect[1]) / rect[3]);
        let area = if zone == Zone::Center {
            rect
        } else {
            region(w, h, zone.vertical(), zone.before(), self.split)
        };
        let label = match zone {
            Zone::Left => "左侧分屏",
            Zone::Right => "右侧分屏",
            Zone::Top => "上方分屏",
            Zone::Bottom => "下方分屏",
            Zone::Center if drag == a || Some(drag) == self.right => "交换位置",
            Zone::Center => "替换当前论文",
        };
        Some(Ghost { area, label })
    }
    pub(super) fn dock_layer(
        &mut self,
        group: Div,
        w: f32,
        h: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        if !cx.has_active_drag() {
            self.ghost = None
        }
        let mut layer = group.relative().on_drag_move(cx.listener(
            move |s, e: &DragMoveEvent<DragTab>, _, cx| {
                let p = e.event.position - e.bounds.origin;
                let next = s.preview(e.drag(cx).0, f32::from(p.x), f32::from(p.y), w, h);
                if s.ghost != next {
                    s.ghost = next;
                    cx.notify()
                }
            },
        ));
        if let Some(Ghost {
            area: [x, y, width, height],
            ..
        }) = self.ghost
        {
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(x + 6.))
                    .top(px(y + 6.))
                    .w(px((width - 12.).max(1.)))
                    .h(px((height - 12.).max(1.)))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(rgba(0x6899e94d))
                    .bg(rgba(0x649aff17)),
            );
        }
        layer
    }
}
#[cfg(test)]
mod tests {
    use super::{Zone,region};
    #[test]
    fn edges_and_center() {
        for (x, y, z) in [
            (0.1, 0.5, Zone::Left),
            (0.9, 0.5, Zone::Right),
            (0.5, 0.1, Zone::Top),
            (0.5, 0.9, Zone::Bottom),
            (0.5, 0.5, Zone::Center),
        ] {
            assert_eq!(Zone::at(x, y), z)
        }
    }
    #[test]
    fn respects_divider() {
        assert_eq!(
            region(1006., 606., false, false, 0.25),
            [256., 0., 750., 606.]
        );
        assert_eq!(region(1006., 606., true, true, 0.25), [0., 0., 1006., 150.]);
    }
}

