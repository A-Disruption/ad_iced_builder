//! Records the builder being used, for the pictures in the README.
//!
//! The builder's window and the project's are drawn off screen, side by side,
//! while a script moves a mouse and types. Everything goes the way it does in
//! the real windows; only the pointer is drawn on afterwards.
//!
//! `SCRIPT` names the script, a step on each line (see [`Recorder::step`]), and
//! `ENCODER` a program that makes a file of the frames, in the folder `OUT`.
//! `showcase/record.ps1` records them all.

use super::*;
use iced::advanced::renderer::Headless as _;
use iced::{Point, Rectangle, Size, mouse};
use iced_test::core::{shell, widget};
use iced_test::futures::futures::{StreamExt, executor::block_on};
use iced_test::runtime::user_interface::{Cache, UserInterface};
use iced_test::runtime::{self, Action};
use iced_test::selector::{Candidate, Selector as _};
use std::io::Write;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_millis(70);
/// The room around the windows.
const AROUND: f32 = 14.0;
const DESKTOP: [u8; 3] = [0x3a, 0x42, 0x55];

struct Pane {
    id: window::Id,
    at: Point,
    size: Size,
    cache: Option<Cache>,
}

struct Output {
    encoder: std::process::Child,
    last: Vec<u8>,
    /// How long the last frame has been there.
    shown: Duration,
}

struct Recorder {
    app: AdUiBuilder,
    renderer: iced::Renderer,
    panes: Vec<Pane>,
    cursor: Point,
    pressed: Option<(window::Id, Instant)>,
    clicked: Option<Instant>,
    modifiers: keyboard::Modifiers,
    sender: mpsc::Sender<Action<Message>>,
    actions: mpsc::Receiver<Action<Message>>,
    operations: Vec<Box<dyn widget::Operation>>,
    stale: Option<Instant>,
    scale: f32,
    output: Option<Output>,
    last_frame: Instant,
}

impl Recorder {
    fn new(editor: Size, project: Option<Size>, scale: f32) -> Self {
        for font in icon::FONTS {
            iced_test::renderer::graphics::text::font_system()
                .write()
                .unwrap()
                .load_font((*font).into());
        }
        let settings = iced::Settings::default();
        let renderer = block_on(iced::Renderer::new(
            iced_test::core::renderer::Settings {
                font: settings.font,
                text_size: settings.text_size,
                line_height: settings.line_height,
                metrics_hinting: settings.metrics_hinting,
            },
            None,
        ))
        .unwrap();

        let (app, _) = AdUiBuilder::new();
        let (sender, actions) = mpsc::channel();
        let mut recorder = Self {
            app,
            renderer,
            panes: Vec::new(),
            cursor: Point::new(editor.width * 0.6, editor.height * 0.6),
            pressed: None,
            clicked: None,
            modifiers: Default::default(),
            sender,
            actions,
            operations: Vec::new(),
            stale: None,
            scale,
            output: None,
            last_frame: Instant::now(),
        };
        recorder.open(WindowEnum::Editor, Point::new(AROUND, AROUND), editor);
        if let Some(size) = project {
            let at = Point::new(editor.width + 2.0 * AROUND, AROUND);
            recorder.open(WindowEnum::Visualizer, at, size);
        }
        recorder
    }

    fn open(&mut self, kind: WindowEnum, at: Point, size: Size) {
        let id = window::Id::unique();
        self.app.windows.insert(id, Window::new(id, kind));
        self.panes.push(Pane { id, at, size, cache: Some(Cache::new()) });
    }

    fn size(&self) -> (usize, usize) {
        let right = self.panes.iter().map(|pane| pane.at.x + pane.size.width).fold(0.0, f32::max);
        let bottom = self.panes.iter().map(|pane| pane.at.y + pane.size.height).fold(0.0, f32::max);
        let whole = |length: f32| ((length + AROUND) * self.scale).round() as usize;
        (whole(right), whole(bottom))
    }

    /// The window under the mouse, or the one it was pressed in.
    fn under(&self) -> Option<window::Id> {
        self.pressed.map(|(id, _)| id).or_else(|| {
            let pane = self
                .panes
                .iter()
                .find(|pane| Rectangle::new(pane.at, pane.size).contains(self.cursor));
            pane.map(|pane| pane.id)
        })
    }

    fn start(&mut self, task: Task<Message>) {
        if let Some(mut stream) = runtime::task::into_stream(task) {
            let sender = self.sender.clone();
            std::thread::spawn(move || {
                while let Some(action) = block_on(stream.next()) {
                    if sender.send(action).is_err() {
                        return;
                    }
                }
            });
        }
    }

    fn tell(&mut self, message: Message) {
        let task = self.app.update(message);
        self.start(task);
    }

    /// Lets every window have the events, and draws them all once the builder
    /// has answered, as the real windows do.
    fn frame(&mut self, events: Vec<event::Event>) {
        if !events.is_empty() {
            self.pass(events, false);
        }
        self.pass(Vec::new(), true);
    }

    fn pass(&mut self, mut events: Vec<event::Event>, draws: bool) {
        while let Ok(action) = self.actions.try_recv() {
            match action {
                Action::Output(message) => self.tell(message),
                Action::Widget(operation) => self.operations.push(operation),
                _ => {}
            }
        }
        match (self.app.run.is_stale(), self.stale) {
            (true, None) => self.stale = Some(Instant::now()),
            (true, Some(since)) if since.elapsed() >= REFRESH_AFTER => {
                self.stale = None;
                self.tell(Message::RefreshRun);
            }
            (false, _) => self.stale = None,
            _ => {}
        }

        let under = self.under();
        let scale = self.scale;
        let (width, height) = self.size();
        let mut picture = if draws { DESKTOP.repeat(width * height) } else { Vec::new() };
        let mut messages = Vec::new();
        let mut operations = std::mem::take(&mut self.operations);
        if draws {
            events.push(event::Event::Window(window::Event::RedrawRequested(Instant::now())));
        }

        for pane in &mut self.panes {
            let here = under == Some(pane.id);
            let at = Point::new(self.cursor.x - pane.at.x, self.cursor.y - pane.at.y);
            let cursor = match here {
                true => mouse::Cursor::Available(at),
                false => mouse::Cursor::Unavailable,
            };
            let events: Vec<_> = events
                .iter()
                .filter(|event| here || matches!(event, event::Event::Window(_)))
                .map(|event| match event {
                    event::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                        event::Event::Mouse(mouse::Event::CursorMoved { position: at })
                    }
                    other => other.clone(),
                })
                .collect();
            let is_editor = pane.at.x == AROUND;
            let theme = match is_editor {
                true => self.app.theme(pane.id),
                false => self.app.project_theme().clone(),
            };
            let mut ui = UserInterface::build(
                self.app.view(pane.id),
                pane.size,
                pane.cache.take().unwrap(),
                &mut self.renderer,
            );
            for operation in &mut operations {
                ui.operate(&self.renderer, operation.as_mut());
            }
            let mut bus = shell::Bus::new();
            let (_, statuses) = ui.update(
                &window::Headless,
                &shell::Waker::noop(),
                &events,
                cursor,
                &mut self.renderer,
                &mut bus,
            );
            messages.extend(bus.drain().map(|(message, _)| message));
            for (event, status) in events.into_iter().zip(statuses) {
                messages.extend(handle_event(event, status, pane.id));
            }

            if !draws {
                pane.cache = Some(ui.into_cache());
                continue;
            }
            let base = iced::theme::Base::base(&theme);
            ui.draw(
                &mut self.renderer,
                &theme,
                &iced::advanced::renderer::Style { text_color: base.text_color },
                cursor,
            );
            pane.cache = Some(ui.into_cache());
            let size = Size::new(
                (pane.size.width * scale).round() as u32,
                (pane.size.height * scale).round() as u32,
            );
            let pixels = self.renderer.screenshot(size, scale, base.background_color);
            let (left, top) = ((pane.at.x * scale) as usize, (pane.at.y * scale) as usize);
            for (row, line) in pixels.chunks_exact(size.width as usize * 4).enumerate() {
                let start = ((top + row) * width + left) * 3;
                let to = &mut picture[start..start + size.width as usize * 3];
                for (to, from) in to.chunks_exact_mut(3).zip(line.chunks_exact(4)) {
                    to.copy_from_slice(&from[..3]);
                }
            }
        }
        for operation in operations {
            if let widget::operation::Outcome::Chain(next) = operation.finish() {
                self.operations.push(next);
            }
        }
        for message in messages {
            self.tell(message);
        }

        if !draws {
            return;
        }
        self.draw_pointer(&mut picture, width, height);
        // Frames are as far apart as they were, for things that move.
        std::thread::sleep(FRAME.saturating_sub(self.last_frame.elapsed()));
        let took = self.last_frame.elapsed();
        self.last_frame = Instant::now();
        self.write(picture, took.min(FRAME * 2));
    }

    fn write(&mut self, picture: Vec<u8>, took: Duration) {
        let Some(output) = &mut self.output else { return };
        output.shown += took;
        if output.last != picture {
            let before = std::mem::replace(&mut output.last, picture);
            let shown = std::mem::take(&mut output.shown);
            if !before.is_empty() {
                send(&mut output.encoder, &before, shown);
            }
        }
    }

    fn draw_pointer(&self, picture: &mut [u8], width: usize, height: usize) {
        const ARROW: [(f32, f32); 7] = [
            (0.0, 0.0), (0.0, 17.0), (4.0, 13.4), (6.8, 19.6), (9.4, 18.4), (6.7, 12.4), (12.0, 12.0),
        ];
        let inside = |x: f32, y: f32| {
            let mut is = false;
            for (index, a) in ARROW.iter().enumerate() {
                let b = ARROW[(index + 1) % ARROW.len()];
                if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
                    is = !is;
                }
            }
            is
        };
        let near = |x: f32, y: f32| {
            (0..8).any(|turn| {
                let angle = turn as f32 * std::f32::consts::FRAC_PI_4;
                inside(x + angle.cos() * 1.3, y + angle.sin() * 1.3)
            })
        };
        let ring = self.clicked.map(|at| at.elapsed().as_secs_f32() / 0.35).filter(|it| *it < 1.0);
        for y in -24..28i32 {
            for x in -24..28i32 {
                let px = (self.cursor.x * self.scale) as i32 + x;
                let py = (self.cursor.y * self.scale) as i32 + y;
                if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                    continue;
                }
                let at = (py as usize * width + px as usize) * 3;
                let mut blend = |color: [f32; 3], part: f32| {
                    for (to, color) in picture[at..at + 3].iter_mut().zip(color) {
                        *to = (*to as f32 * (1.0 - part) + color * part) as u8;
                    }
                };
                if let Some(ring) = ring {
                    let away = ((x * x + y * y) as f32).sqrt() / self.scale;
                    let line = (1.0 - (away - 6.0 - 12.0 * ring).abs() / 1.6).max(0.0);
                    blend([120.0, 200.0, 255.0], line * (1.0 - ring));
                }
                let (mut edge, mut fill) = (0, 0);
                for part in 0..9 {
                    let x = (x as f32 + (part % 3) as f32 / 3.0) / self.scale / 0.95;
                    let y = (y as f32 + (part / 3) as f32 / 3.0) / self.scale / 0.95;
                    fill += inside(x, y) as u8;
                    edge += near(x, y) as u8;
                }
                blend([15.0; 3], edge as f32 / 9.0);
                blend([255.0; 3], fill as f32 / 9.0);
            }
        }
    }

    fn wait(&mut self, millis: u64) {
        let until = Instant::now() + Duration::from_millis(millis);
        while Instant::now() < until {
            self.frame(Vec::new());
        }
    }

    fn move_to(&mut self, to: Point) {
        let from = self.cursor;
        let far = from.distance(to);
        if far < 1.0 {
            return;
        }
        // Without a recording nobody watches it on its way.
        let steps = if self.output.is_some() { (far / 90.0).clamp(3.0, 9.0) as i32 } else { 2 };
        for step in 1..=steps {
            let done = step as f32 / steps as f32;
            let eased = done * done * (3.0 - 2.0 * done);
            self.cursor = Point::new(from.x + (to.x - from.x) * eased, from.y + (to.y - from.y) * eased);
            let position = self.cursor;
            self.frame(vec![event::Event::Mouse(mouse::Event::CursorMoved { position })]);
        }
    }

    fn press(&mut self, button: mouse::Button) {
        self.clicked = Some(Instant::now());
        let under = self.under();
        self.frame(vec![event::Event::Mouse(mouse::Event::ButtonPressed(button))]);
        self.pressed = under.map(|id| (id, Instant::now()));
    }

    fn release(&mut self, button: mouse::Button) {
        self.frame(vec![event::Event::Mouse(mouse::Event::ButtonReleased(button))]);
        self.pressed = None;
    }

    fn click(&mut self, at: Point, button: mouse::Button) {
        self.move_to(at);
        self.press(button);
        self.release(button);
        self.wait(if self.output.is_some() { 260 } else { 80 });
    }

    fn key(&mut self, key: keyboard::Key, text: Option<&str>) {
        let pressed = iced_test::simulator::press_key(key.clone(), text.map(Into::into));
        let pressed = match pressed {
            event::Event::Keyboard(keyboard::Event::KeyPressed {
                key, modified_key, physical_key, location, repeat, text, ..
            }) => event::Event::Keyboard(keyboard::Event::KeyPressed {
                key, modified_key, physical_key, location, repeat, text, modifiers: self.modifiers,
            }),
            other => other,
        };
        self.frame(vec![pressed, iced_test::simulator::release_key(key)]);
    }

    fn with(&mut self, modifiers: keyboard::Modifiers) {
        self.modifiers = modifiers;
        self.frame(vec![event::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers))]);
    }

    /// What can be read in the windows, and where.
    fn texts(&mut self) -> Vec<(bool, String, Rectangle)> {
        let mut all = Vec::new();
        for pane in &mut self.panes {
            let find = |candidate: Candidate<'_>| match candidate {
                Candidate::Text { content, visible_bounds, .. } => Some((content.to_string(), visible_bounds)),
                Candidate::TextInput { state, visible_bounds, .. } => {
                    Some((format!("[{}]", state.text()), visible_bounds))
                }
                _ => None,
            };
            let mut ui = UserInterface::build(
                self.app.view(pane.id),
                pane.size,
                pane.cache.take().unwrap(),
                &mut self.renderer,
            );
            let mut operation = find.find_all();
            ui.operate(&self.renderer, &mut widget::operation::black_box(&mut operation));
            pane.cache = Some(ui.into_cache());
            if let widget::operation::Outcome::Some(found) = widget::Operation::finish(&operation) {
                let offset = iced::Vector::new(pane.at.x, pane.at.y);
                all.extend(found.into_iter().filter_map(|(text, bounds): (String, Option<Rectangle>)| {
                    Some((pane.at.x == AROUND, text, bounds? + offset))
                }));
            }
        }
        all
    }

    /// `"text"`, `"text"#2` for the second of them, `p"text"` in the project's
    /// window or `x,y`; and `+x,y` after any of those to go beside it.
    fn place(&mut self, what: &str) -> Point {
        let pair = |text: &str| {
            let (x, y) = text.split_once(',').unwrap_or_else(|| panic!("{text}: no x,y"));
            (x.trim().parse::<f32>().unwrap(), y.trim().parse::<f32>().unwrap())
        };
        let Some((before, rest)) = what.split_once('"') else {
            let (x, y) = pair(what);
            return Point::new(x, y);
        };
        let (text, after) = rest.rsplit_once('"').unwrap();
        let (number, beside) = after.split_once('+').unwrap_or((after, "0,0"));
        let number = number.strip_prefix('#').map_or(1, |number| number.parse().unwrap());
        let (x, y) = pair(beside);
        for _ in 0..30 {
            let found = self.texts().into_iter().filter(|(editor, it, _)| *editor != (before == "p") && it == text);
            if let Some((_, _, bounds)) = found.collect::<Vec<_>>().into_iter().nth(number - 1) {
                return bounds.center() + iced::Vector::new(x, y);
            }
            self.frame(Vec::new());
        }
        self.list();
        self.shot("missing");
        panic!("{what} is not there");
    }

    fn list(&mut self) {
        for (editor, text, at) in self.texts() {
            let window = if editor { "" } else { "p" };
            println!("{window}{text:?} {:.0},{:.0} {:.0}x{:.0}", at.center_x(), at.center_y(), at.width, at.height);
        }
    }

    /// Writes the windows as they are, to look at.
    fn shot(&mut self, name: &str) {
        let output = self.output.replace(Output {
            encoder: encoder(self.size(), &format!("{name}.png")),
            last: Vec::new(),
            shown: Duration::ZERO,
        });
        self.frame(Vec::new());
        self.finish();
        self.output = output;
    }

    fn finish(&mut self) {
        if let Some(mut output) = self.output.take() {
            send(&mut output.encoder, &output.last, output.shown.max(FRAME));
            drop(output.encoder.stdin.take());
            assert!(output.encoder.wait().unwrap().success());
        }
    }

    fn step(&mut self, line: &str) {
        let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = rest.trim();
        match name {
            "load" => {
                let text = std::fs::read_to_string(out().join(rest)).unwrap();
                let data = persistence::deserialize_project(&text).unwrap();
                let task = self.app.become_project(data);
                self.start(task);
                self.wait(300);
            }
            "save" => self.app.save_to_path(&out().join(rest)).unwrap(),
            "name" => {
                self.app.app_name = rest.to_string();
                self.app.regenerate_code();
            }
            "export" => {
                if let Err(refused) = self.app.write_project(std::path::Path::new(rest), false) {
                    panic!("not exported: {refused:?}");
                }
            }
            "record" => {
                let output = Output {
                    encoder: encoder(self.size(), rest),
                    last: Vec::new(),
                    shown: Duration::ZERO,
                };
                self.output = Some(output);
            }
            "stop" => self.finish(),
            "list" => self.list(),
            "shot" => self.shot(rest),
            "wait" => self.wait(rest.parse().unwrap()),
            "move" => {
                let at = self.place(rest);
                self.move_to(at);
            }
            "click" | "menu" => {
                let at = self.place(rest);
                let button = if name == "menu" { mouse::Button::Right } else { mouse::Button::Left };
                self.click(at, button);
            }
            "drag" => {
                let (from, to) = rest.split_once(" to ").unwrap();
                let from = self.place(from);
                self.move_to(from);
                self.press(mouse::Button::Left);
                let to = self.place(to);
                self.move_to(to);
                self.wait(200);
                self.release(mouse::Button::Left);
                self.wait(200);
            }
            "scroll" => {
                let y = rest.parse().unwrap();
                let delta = mouse::ScrollDelta::Lines { x: 0.0, y };
                self.frame(vec![event::Event::Mouse(mouse::Event::WheelScrolled { delta })]);
            }
            "type" => {
                for letter in rest.chars() {
                    let text = letter.to_string();
                    self.key(keyboard::Key::Character(text.as_str().into()), Some(&text));
                }
                self.wait(150);
            }
            "replace" => {
                self.with(keyboard::Modifiers::CTRL);
                self.key(keyboard::Key::Character("a".into()), None);
                self.with(Default::default());
                self.step(&format!("type {rest}"));
            }
            "key" => {
                use keyboard::key::Named;
                let key = match rest {
                    "enter" => Named::Enter,
                    "escape" => Named::Escape,
                    "tab" => Named::Tab,
                    "down" => Named::ArrowDown,
                    "delete" => Named::Delete,
                    "backspace" => Named::Backspace,
                    other => panic!("{other} is no key"),
                };
                self.key(keyboard::Key::Named(key), None);
                self.wait(150);
            }
            other => panic!("{other} is no step"),
        }
    }
}

/// Where everything that is made goes.
fn out() -> PathBuf {
    std::env::var("OUT").unwrap().into()
}

fn encoder((width, height): (usize, usize), name: &str) -> std::process::Child {
    std::process::Command::new(std::env::var("ENCODER").unwrap())
        .arg(out().join(name))
        .args([width.to_string(), height.to_string()])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap()
}

fn send(encoder: &mut std::process::Child, picture: &[u8], shown: Duration) {
    let to = encoder.stdin.as_mut().unwrap();
    to.write_all(&(shown.as_millis() as u32).to_le_bytes()).unwrap();
    to.write_all(picture).unwrap();
}

#[test]
#[ignore = "records what the script in SCRIPT does"]
fn showcase() {
    let script = std::fs::read_to_string(std::env::var("SCRIPT").unwrap()).unwrap();
    let mut lines = script.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#'));
    // The first line: the size of each window, and how large to draw them.
    let sizes: Vec<f32> = lines.next().unwrap().split(' ').map(|it| it.parse().unwrap()).collect();
    let project = (sizes[2] > 0.0).then(|| Size::new(sizes[2], sizes[3]));
    let mut recorder = Recorder::new(Size::new(sizes[0], sizes[1]), project, sizes[4]);

    recorder.wait(300);
    for line in lines {
        recorder.step(line);
    }
    recorder.finish();
}
