//! What lies over the kit sheet: the selection, labels and guides. It is also what the pointer
//! works on.
//!
//! The wheel zooms, two fingers move the sheet, and so does the middle button. The left button
//! selects and drags keys, or draws a box round some; Shift adds to the selection, and Alt lets
//! keys go anywhere.

use std::cmp::Reverse;

use fusio_core::kit::kit::Kit;
use fusio_core::profile::SculptRow;
use fusio_studio::spatial::{self, KeyAt, key_at, keys_in, snapped};
use iced::keyboard::{self, Modifiers};
use iced::mouse::{self, Button, Interaction, ScrollDelta};
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, LineDash, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, alignment};
use kurbo::{Rect, Vec2};

use super::camera::{Camera, from_middle};
use super::{distance, rounded};
use crate::app::{DIVIDER, Grip, Message, Shown, Studio};
use crate::theme::{MONO, MONO_MEDIUM, SMALL};

pub struct Overlay<'a>(pub &'a Studio);

/// How far the pointer goes, in pixels, before a click is a drag.
const SLACK: f32 = 3.0;

#[derive(Debug, Default)]
pub struct Pointer {
    /// The size that was last told.
    told: Size,
    does: Does,
    over: Option<KeyAt>,
    modifiers: Modifiers,
}

#[derive(Debug, Default, Clone, Copy)]
enum Does {
    #[default]
    Nothing,
    /// Move the sheet, from here.
    Pan(Point),
    /// The button is down on this key, since here.
    Hold(KeyAt, Point),
    /// Move the selected keys, by this one.
    Drag {
        key: KeyAt,
        from: Point,
        start: kurbo::Point,
        grip: Grip,
    },
    /// Draw a box, from here.
    Box(Point),
}

impl canvas::Program<Message> for Overlay<'_> {
    type State = Pointer;

    fn update(
        &self,
        pointer: &mut Pointer,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let size = bounds.size();
        if pointer.told != size {
            pointer.told = size;
            return Some(Action::publish(Message::SheetSized(size)));
        }
        if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
            pointer.modifiers = *modifiers;
            return None;
        }
        if super::is_left(event) {
            pointer.does = Does::Nothing;
            return None;
        }
        let camera = self.0.camera?;
        let Event::Mouse(event) = event else {
            return None;
        };
        // While a button is down, the pointer may leave the sheet, and the window as well.
        let at = cursor.position_from(bounds.position());
        if let mouse::Event::ButtonReleased(button) = event {
            // Another one may go down and up again meanwhile.
            let is_it = pointer.does.is_with(*button);
            return is_it.then(|| self.release(pointer, at, camera, size))?;
        }
        let at = at?;
        let is_over = cursor.is_over(bounds);
        match event {
            // At the lower edge it is the divider that is pressed.
            mouse::Event::ButtonPressed(button)
                if is_over && !(self.0.shown == Shown::Split && at.y > size.height - DIVIDER) =>
            {
                self.press(pointer, *button, at, camera, size)
            }
            mouse::Event::CursorMoved { .. } => self.drag(pointer, at, camera, size, is_over),
            mouse::Event::WheelScrolled { delta } if is_over => {
                let zoomed = |steps: f32| {
                    let factor = 1.12_f64.powf(steps.clamp(-4.0, 4.0).into());
                    camera.zoomed(factor, from_middle(at, size), self.0.scale)
                };
                let look = match *delta {
                    ScrollDelta::Lines { y, .. } => zoomed(y),
                    ScrollDelta::Pixels { y, .. } if pointer.modifiers.command() => {
                        zoomed(y / 24.0)
                    }
                    ScrollDelta::Pixels { x, y } => camera.moved(Vec2::new(x.into(), y.into())),
                };
                Some(Action::publish(Message::Look(look)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        pointer: &Pointer,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let Some(camera) = self.0.camera else {
            return Vec::new();
        };
        let mut frame = Frame::new(renderer, bounds.size());
        self.kits(&mut frame, camera);
        self.rows(&mut frame, camera);
        self.keys(&mut frame, camera, pointer);
        if let (Does::Box(from), Some(at)) = (pointer.does, cursor.position_from(bounds.position()))
        {
            let corner = Point::new(from.x.min(at.x), from.y.min(at.y));
            let area = Size::new((from.x - at.x).abs(), (from.y - at.y).abs());
            frame.fill_rectangle(corner, area, self.0.tokens.brand_soft);
            let line = Stroke::default().with_color(self.0.tokens.brand);
            frame.stroke_rectangle(corner, area, line);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        pointer: &Pointer,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Interaction {
        match pointer.does {
            Does::Pan(_) | Does::Drag { .. } => Interaction::Grabbing,
            Does::Box(_) => Interaction::Crosshair,
            _ if !cursor.is_over(bounds) => Interaction::None,
            _ if self.over(pointer).is_some() => Interaction::Pointer,
            _ => Interaction::Idle,
        }
    }
}

impl Does {
    /// Whether it goes on as long as this button is down.
    fn is_with(self, button: Button) -> bool {
        match self {
            Self::Nothing => false,
            Self::Pan(_) => matches!(button, Button::Middle | Button::Right),
            Self::Hold(..) | Self::Drag { .. } | Self::Box(_) => button == Button::Left,
        }
    }
}

/// What the pointer does.
impl Overlay<'_> {
    /// The key below the pointer. It may be gone since the pointer moved last.
    fn over(&self, pointer: &Pointer) -> Option<KeyAt> {
        let over = pointer.over.filter(|at| self.0.shows(at.kit));
        over.filter(|&at| spatial::has(&self.0.keyset, at))
    }

    fn press(
        &self,
        pointer: &mut Pointer,
        button: Button,
        at: Point,
        camera: Camera,
        size: Size,
    ) -> Option<Action<Message>> {
        let studio = self.0;
        match button {
            // Whoever drags keys goes on with that.
            Button::Middle | Button::Right if pointer.does.is_with(Button::Left) => {
                Some(Action::capture())
            }
            Button::Middle | Button::Right => {
                pointer.does = Does::Pan(at);
                Some(Action::capture())
            }
            // It was let go where nobody heard it.
            Button::Left if matches!(pointer.does, Does::Drag { .. }) => {
                self.release(pointer, Some(at), camera, size)
            }
            Button::Left => {
                let adds = pointer.modifiers.shift();
                let place = camera.to_sheet(at, size);
                let Some(key) = key_at(studio.keys_on_sheet(), &studio.selected, place) else {
                    pointer.does = Does::Box(at);
                    let none = Action::publish(Message::Select(Vec::new()));
                    return Some(if adds {
                        Action::capture()
                    } else {
                        none.and_capture()
                    });
                };
                let is_selected = studio.selected.contains(&key);
                pointer.does = Does::Hold(key, at);
                let selected = match (adds, is_selected) {
                    (false, true) => return Some(Action::capture()),
                    (false, false) => vec![key],
                    (true, true) => {
                        pointer.does = Does::Nothing;
                        let others = studio.selected.iter().copied();
                        others.filter(|other| *other != key).collect()
                    }
                    (true, false) => [&studio.selected[..], &[key]].concat(),
                };
                Some(Action::publish(Message::Select(selected)).and_capture())
            }
            _ => None,
        }
    }

    fn drag(
        &self,
        pointer: &mut Pointer,
        at: Point,
        camera: Camera,
        size: Size,
        is_over: bool,
    ) -> Option<Action<Message>> {
        match pointer.does {
            Does::Nothing => {
                let place = camera.to_sheet(at, size);
                let over = is_over
                    .then(|| key_at(self.0.keys_on_sheet(), &self.0.selected, place))
                    .flatten();
                (std::mem::replace(&mut pointer.over, over) != over).then(Action::request_redraw)
            }
            Does::Pan(from) => {
                pointer.does = Does::Pan(at);
                let by = Vec2::new((at.x - from.x).into(), (at.y - from.y).into());
                Some(Action::publish(Message::Look(camera.moved(by))).and_capture())
            }
            Does::Hold(key, _) if !spatial::has(&self.0.keyset, key) => {
                pointer.does = Does::Nothing;
                None
            }
            Does::Hold(key, from) if distance(at, from) > SLACK => {
                let (kit, found) = self.0.key(key);
                let start = spatial::rect(kit, found).origin();
                let grip = self.0.grip;
                pointer.does = Does::Drag {
                    key,
                    from,
                    start,
                    grip,
                };
                self.drag(pointer, at, camera, size, is_over)
            }
            Does::Hold(..) => None,
            Does::Drag {
                from, start, grip, ..
            } => {
                let by = Vec2::new((at.x - from.x).into(), (at.y - from.y).into()) / camera.zoom;
                let step = self.0.snap.filter(|_| !pointer.modifiers.alt());
                let by = snapped(start, by, step);
                Some(Action::publish(Message::Drag(grip, by)).and_capture())
            }
            Does::Box(_) => Some(Action::request_redraw().and_capture()),
        }
    }

    /// The button is up again, here, or somewhere that nobody knows.
    fn release(
        &self,
        pointer: &mut Pointer,
        at: Option<Point>,
        camera: Camera,
        size: Size,
    ) -> Option<Action<Message>> {
        match std::mem::take(&mut pointer.does) {
            Does::Nothing => None,
            // A click on one of several selected keys leaves only that one.
            Does::Hold(key, _) if !pointer.modifiers.shift() => {
                Some(Action::publish(Message::Select(vec![key])).and_capture())
            }
            Does::Pan(_) | Does::Hold(..) => Some(Action::capture()),
            Does::Drag { .. } => Some(Action::publish(Message::Drop).and_capture()),
            Does::Box(from) => {
                let Some(at) = at.filter(|at| distance(*at, from) > SLACK) else {
                    return Some(Action::request_redraw().and_capture());
                };
                let corners = [from, at].map(|corner| camera.to_sheet(corner, size));
                let area = Rect::from_points(corners[0], corners[1]);
                let mut keys = keys_in(self.0.keys_on_sheet(), area);
                if pointer.modifiers.shift() {
                    keys.extend(&self.0.selected);
                }
                Some(Action::publish(Message::Select(keys)).and_capture())
            }
        }
    }
}

/// What shows over the sheet.
impl Overlay<'_> {
    fn text(content: impl Into<String>, position: Point, size: f32, color: Color) -> Text {
        Text {
            content: content.into(),
            position,
            color,
            size: size.into(),
            font: MONO,
            ..Text::default()
        }
    }

    /// Every kit's name and place, below its front left corner, as far as there is room for them.
    fn kits(&self, frame: &mut Frame, camera: Camera) {
        const SIZE: f32 = 9.5;
        // Kits usually lie half a unit apart.
        if camera.zoom / 2.0 < f64::from(SIZE) * 1.4 {
            return;
        }
        let backdrop = self.0.keyset.backdrop.hex.to_lab().l;
        let ink = if backdrop > 55.0 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let kits = self.0.keyset.kits.iter().enumerate();
        for (n, kit) in kits.filter(|(_, kit)| !self.0.hidden.contains(&kit.id)) {
            let area = kit.bounds() + kit.at.to_vec2();
            let at = camera.to_screen(kurbo::Point::new(area.x0, area.y1), frame.size());
            let (x, y) = (kit.at.x, kit.at.y);
            let mut label = format!("{} ({x:.2}u, {y:.2}u)", kit.id);
            if label.len() as f64 * f64::from(SIZE) * 0.6 > area.width() * camera.zoom {
                label.clone_from(&kit.id);
            }
            let strength = if n == self.0.kit { 0.85 } else { 0.5 };
            let ink = ink.scale_alpha(strength);
            frame.fill_text(Self::text(
                label,
                Point::new(at.x + 2.0, at.y + 2.0),
                SIZE,
                ink,
            ));
        }
    }

    /// The sculpt row of each row of the kit that is worked on, at the left of the sheet.
    fn rows(&self, frame: &mut Frame, camera: Camera) {
        let studio = self.0;
        let kit = studio.kit().filter(|kit| !studio.hidden.contains(&kit.id));
        let Some(kit) = kit else { return };
        let left = camera
            .to_screen(studio.sheet_area().origin(), frame.size())
            .x;
        let chosen: Vec<f64> = studio
            .selected
            .iter()
            .filter(|at| at.kit == studio.kit)
            .map(|&at| studio.key(at).1.rect.y0)
            .collect();
        for (y, row) in rows_of(kit) {
            let place = kurbo::Point::new(0.0, y + 0.5 + kit.at.y);
            let at = Point::new(left - 10.0, camera.to_screen(place, frame.size()).y);
            let is_chosen = chosen.iter().any(|chosen| (chosen - y).abs() < 0.5);
            let ink = if is_chosen {
                studio.tokens.brand
            } else {
                studio.tokens.canvas_ink
            };
            frame.fill_text(Text {
                align_x: iced::advanced::text::Alignment::Right,
                align_y: alignment::Vertical::Center,
                font: if is_chosen { MONO_MEDIUM } else { MONO },
                ..Self::text(row.to_string(), at, 11.0, ink)
            });
        }
    }

    fn keys(&self, frame: &mut Frame, camera: Camera, pointer: &Pointer) {
        let studio = self.0;
        let tokens = studio.tokens;
        let size = frame.size();
        let ring = |at: KeyAt| {
            let (kit, key) = studio.key(at);
            let corners = spatial::outline(kit, key).into_iter();
            let corners: Vec<_> = corners.map(|place| camera.to_screen(place, size)).collect();
            rounded(&corners, SMALL)
        };
        let line = |colour: Color, width| Stroke::default().with_color(colour).with_width(width);

        if let Does::Drag { key, grip, .. } = pointer.does
            && grip == studio.grip
            && spatial::has(&studio.keyset, key)
        {
            self.guides(frame, camera, key);
        }
        for &at in studio.overlapping.iter().filter(|at| studio.shows(at.kit)) {
            frame.fill(&ring(at), tokens.error_soft);
            frame.stroke(&ring(at), line(tokens.error, 1.5));
        }
        let over = self.over(pointer);
        if let Some(over) = over.filter(|over| !studio.selected.contains(over)) {
            frame.stroke(&ring(over), line(tokens.brand_line, 1.5));
        }
        for &at in &studio.selected {
            let ring = ring(at);
            frame.stroke(&ring, line(tokens.brand_line, 5.0));
            frame.stroke(&ring, line(tokens.brand, 2.0));
        }
        if let [only] = studio.selected[..] {
            self.callout(frame, camera, only);
        }
    }

    /// Lines along the back and left edge of a key that is dragged, where others stop as well.
    fn guides(&self, frame: &mut Frame, camera: Camera, at: KeyAt) {
        let (kit, key) = self.0.key(at);
        let own = spatial::rect(kit, key);
        let others = || {
            let others = self.0.keys_on_sheet();
            let others = others.filter(|(at, _, _)| !self.0.selected.contains(at));
            others.map(|(_, kit, key)| spatial::rect(kit, key))
        };
        let size = frame.size();
        let corner = camera.to_screen(own.origin(), size);
        let dashed = Stroke {
            line_dash: LineDash {
                segments: &[4.0, 4.0],
                offset: 0,
            },
            ..Stroke::default().with_color(self.0.tokens.brand)
        };
        if others().any(|other| (other.x0 - own.x0).abs() < 1e-6) {
            let line = Path::line(Point::new(corner.x, 0.0), Point::new(corner.x, size.height));
            frame.stroke(&line, dashed);
        }
        if others().any(|other| (other.y0 - own.y0).abs() < 1e-6) {
            let line = Path::line(Point::new(0.0, corner.y), Point::new(size.width, corner.y));
            frame.stroke(&line, dashed);
        }
    }

    /// The size and the row of a key, over its back left corner.
    fn callout(&self, frame: &mut Frame, camera: Camera, at: KeyAt) {
        const SIZE: f32 = 9.5;
        const HEIGHT: f32 = 16.0;
        let (kit, key) = self.0.key(at);
        let label = format!("{} · {}", key.cap.size(), key.cap.row());
        // Every character of this face is 0.6 of its size wide.
        let width = label.chars().count() as f32 * SIZE * 0.6 + 12.0;
        let area = key.footprint().moved(kit.at.to_vec2()).bounds();
        let corner = camera.to_screen(area.origin(), frame.size());
        let corner = Point::new(corner.x - 1.0, corner.y - HEIGHT - 4.0);
        let pill = Path::rounded_rectangle(corner, Size::new(width, HEIGHT), 3.0.into());
        frame.fill(&pill, self.0.tokens.brand_fill);
        let middle = Point::new(corner.x + 6.0, corner.y + HEIGHT / 2.0);
        frame.fill_text(Text {
            align_y: alignment::Vertical::Center,
            ..Self::text(label, middle, SIZE, self.0.tokens.on_fill)
        });
    }
}

/// Where the rows of a kit are, and their sculpt rows. Where keys are between two rows, the one with
/// more keys counts.
fn rows_of(kit: &Kit) -> Vec<(f64, SculptRow)> {
    let mut rows: Vec<(f64, SculptRow, usize)> = Vec::new();
    for key in kit.keys.iter().filter(|key| key.rotation_deg == 0.0) {
        let y = key.rect.y0;
        match rows
            .iter_mut()
            .find(|(known, _, _)| (known - y).abs() < 0.1)
        {
            Some((_, _, keys)) => *keys += 1,
            None => rows.push((y, key.cap.row(), 1)),
        }
    }
    rows.sort_by_key(|(_, _, keys)| Reverse(*keys));
    let mut apart: Vec<(f64, SculptRow)> = Vec::new();
    for (y, row, _) in rows {
        if apart.iter().all(|(known, _)| (known - y).abs() > 0.9) {
            apart.push((y, row));
        }
    }
    apart.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    apart
}

#[cfg(test)]
mod tests {
    use kurbo::Vec2;

    use super::*;
    use crate::testing::demo;

    #[test]
    fn a_key_between_two_rows_is_no_row() {
        let mut kit = demo().kits.remove(0);
        let rows = rows_of(&kit);
        assert_eq!(rows.len(), 6);
        let key = kit.keys.iter_mut().find(|key| key.legend == "Caps Lock");
        let key = key.unwrap();
        key.rect = key.rect + Vec2::new(0.0, 0.5);
        assert_eq!(rows_of(&kit), rows);
    }
}
