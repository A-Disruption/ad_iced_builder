//! The conversation with an AI that works on the open project.

use crate::ai::{Program, Running, Said, SignIn};
use crate::follow::Files;
use crate::ui::widget::{button, column, container, hint, pick_list, row, rule, scrollable, space, text, text_editor, tooltip};
use crate::{icon, ui};
use iced::widget::markdown;
use iced::{Center, Element, Fill, Theme, Widget as _, keyboard};
use std::path::PathBuf;

const WIDTH: f32 = 380.0;

#[derive(Default)]
pub struct Chat {
    pub open: bool,
    pub input: text_editor::Content,
    lines: Vec<Line>,
    /// How the program is signed in, once it said so.
    sign_in: Option<SignIn>,
    /// The person wants to pay by use.
    may_cost: bool,
    /// What the program calls this conversation, once it began.
    pub session: Option<String>,
    /// The project it is about.
    pub project: Option<PathBuf>,
    pub running: Option<Running>,
    /// Counts the messages, so that what an earlier one still says is told
    /// from the answer to this one.
    turn: usize,
    stopped: bool,
    /// The person changed the project while the AI is at work, and has to say
    /// what is to become of that.
    pub question: bool,
    /// What the AI wrote in the meantime.
    pub held: Option<Files>,
}

enum Line {
    Person(String),
    Reply(markdown::Content),
    /// What the AI did, and how often in a row.
    Did(String, usize),
    Refused(String),
    Failed(String),
    /// About the conversation itself.
    Note(String),
    /// The AI is done, after changing the project.
    Built,
}

#[derive(Debug, Clone)]
pub enum Message {
    Toggle,
    Pick(Program),
    Check,
    Checked(Program, SignIn),
    SignIn,
    MayCost,
    Typed(text_editor::Action),
    Send,
    Said(usize, Said),
    Stop,
    New,
    SaveProject,
    /// Leaves word in the project's folder for an AI in a terminal.
    Terminal,
    /// Ends the AI's work, for the person's own change.
    KeepMine,
    /// Takes the person's own change back, for the AI's work.
    LetItWork,
    TakeBack,
    SaveTemplate,
    Link(String),
}

impl Chat {
    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    /// What was typed, if it can be sent now.
    pub fn to_send(&self) -> Option<String> {
        let text = self.input.text().trim().to_string();
        (!text.is_empty() && !self.is_busy() && self.may_run()).then_some(text)
    }

    fn may_run(&self) -> bool {
        match self.sign_in {
            Some(SignIn::Plan(_) | SignIn::Unknown) => true,
            Some(SignIn::Paid(_)) => self.may_cost,
            None | Some(SignIn::Missing | SignIn::None) => false,
        }
    }

    pub fn is_checked(&self) -> bool {
        self.sign_in.is_some()
    }

    pub fn check_again(&mut self) {
        self.sign_in = None;
        self.may_cost = false;
    }

    pub fn checked(&mut self, sign_in: SignIn) {
        self.sign_in = Some(sign_in);
    }

    pub fn may_cost(&mut self) {
        self.may_cost = true;
    }

    /// Another program knows nothing of what was said to the one before.
    pub fn with_another(&mut self, program: Program) {
        self.check_again();
        self.session = None;
        if !self.lines.is_empty() {
            self.note(format!("Now with {program}, which does not know what was said above."));
        }
    }

    pub fn start_over(&mut self) {
        self.stop();
        self.running = None;
        self.turn += 1;
        self.lines.clear();
        self.session = None;
    }

    /// A message goes out. Returns its number.
    pub fn sent(&mut self, text: String, running: Running) -> usize {
        self.input = text_editor::Content::new();
        self.lines.push(Line::Person(text));
        self.running = Some(running);
        self.stopped = false;
        self.turn += 1;
        self.turn
    }

    pub fn stop(&mut self) {
        if let Some(running) = &self.running {
            self.stopped = true;
            running.stop();
        }
    }

    pub fn note(&mut self, note: String) {
        self.lines.push(Line::Note(note));
    }

    pub fn failed(&mut self, problem: String) {
        self.lines.push(Line::Failed(problem));
    }

    /// Takes in what the AI says. `built` if this message changed the project.
    /// Returns whether it is done.
    pub fn said(&mut self, turn: usize, said: Said, built: bool) -> bool {
        if turn != self.turn || self.running.is_none() {
            return false;
        }
        match said {
            Said::Session(session) => self.session = Some(session),
            Said::Reply => self.lines.push(Line::Reply(markdown::Content::new())),
            Said::Text(text) => match self.lines.last_mut() {
                Some(Line::Reply(reply)) => reply.push_str(&text),
                _ => self.lines.push(Line::Reply(markdown::Content::parse(&text))),
            },
            Said::Did(what) => match self.lines.last_mut() {
                Some(Line::Did(before, times)) if *before == what => *times += 1,
                _ => self.lines.push(Line::Did(what, 1)),
            },
            Said::Refused(what) => self.lines.push(Line::Refused(what)),
            Said::Failed(problem) => self.failed(problem),
            Said::Ended => {
                self.running = None;
                if self.stopped {
                    self.note("Stopped".to_string());
                }
                if built {
                    self.lines.push(Line::Built);
                }
                return true;
            }
        }
        false
    }

    /// `sees` is what goes along with a message, in words.
    pub fn view<'a>(&'a self, program: Program, sees: String, saved: bool, theme: &Theme) -> Element<'a, Message> {
        let small = |icon: iced::widget::Text<'a, Theme>, about: &'static str, message: Option<Message>| {
            hint(
                button(icon.size(ui::BODY).center()).width(30).padding(7).style(button::text).on_press_maybe(message),
                about,
            )
            .position(tooltip::Position::Bottom)
        };
        let programs = pick_list(Some(program), Program::ALL, |program: &Program| program.to_string());
        let programs = match self.is_busy() {
            true => programs,
            false => programs.on_select(Message::Pick),
        };
        let top = row![
            programs.width(140),
            space::horizontal(),
            small(icon::plus(), "New conversation", (!self.lines.is_empty()).then_some(Message::New)),
            small(icon::x(), "Close", Some(Message::Toggle)),
        ]
        .spacing(4)
        .align_y(Center);

        let last = self.lines.len().saturating_sub(1);
        let lines = self.lines.iter().enumerate().map(|(at, line)| self.line(line, at == last, theme));
        let mut talk = column(lines).spacing(10).width(Fill);
        if self.lines.is_empty() {
            talk = talk.push(self.hello());
        }
        if self.is_busy() {
            talk = talk.push(text("Working…").size(ui::SMALL).style(text::secondary).boxed());
        }
        let talk = scrollable(container(talk).padding([10, 14])).anchor_bottom().height(Fill).width(Fill);

        let input = text_editor(&self.input)
            .placeholder("What should it build or change?")
            .height(92)
            .padding(10)
            .on_action(Message::Typed)
            .key_binding(|press| {
                let sends = press.key == keyboard::Key::Named(keyboard::key::Named::Enter) && !press.modifiers.shift();
                match sends && press.is_focused {
                    true => Some(text_editor::Binding::Custom(Message::Send)),
                    false => text_editor::Binding::from_key_press(press),
                }
            });
        let action = match self.is_busy() {
            true => button(text("Stop").size(ui::BODY)).style(button::secondary).on_press(Message::Stop),
            false => {
                let ready = saved && self.to_send().is_some();
                button(text("Send").size(ui::BODY)).on_press_maybe(ready.then_some(Message::Send))
            }
        };
        let below = column![].extend(self.notice(program, saved)).push(input.boxed()).push(
            row![
                hint(
                    text(format!("Sees: {sees}")).size(ui::SMALL).style(text::secondary).width(Fill),
                    "It is told which page is open and what is selected",
                ),
                action.padding([5, 14]),
            ]
            .spacing(10)
            .align_y(Center)
            .boxed(),
        );

        container(column![
            container(top).padding(iced::padding::vertical(6).left(14).right(8)),
            rule::horizontal(1),
            talk,
            rule::horizontal(1),
            container(below.spacing(8)).padding(12),
        ])
        .width(WIDTH)
        .height(Fill)
        .style(container::canvas)
        .boxed()
    }

    fn line<'a>(&'a self, line: &'a Line, is_last: bool, theme: &Theme) -> Element<'a, Message> {
        let quiet = |words: String| text(words).size(ui::SMALL).style(text::secondary);
        match line {
            Line::Person(said) => row![
                space().width(36),
                container(text(said).size(ui::BODY)).padding([8, 12]).width(Fill).style(container::card),
            ]
            .boxed(),
            Line::Reply(reply) => {
                let mut settings = markdown::Settings::with_text_size(ui::BODY);
                settings.h1_size = ui::TITLE.into();
                settings.h2_size = ui::TITLE.into();
                settings.h3_size = ui::BODY.into();
                markdown::view(reply.items(), settings, theme.clone()).map(|link| Message::Link(link.to_string())).boxed()
            }
            Line::Did(what, 1) => quiet(what.clone()).boxed(),
            Line::Did(what, times) => quiet(format!("{what} ({times} times)")).boxed(),
            Line::Refused(what) => {
                text(format!("Not allowed: {what}")).size(ui::SMALL).style(text::warning).boxed()
            }
            Line::Failed(problem) => text(problem).size(ui::BODY).style(text::danger).boxed(),
            Line::Note(note) => quiet(note.clone()).width(Fill).center().boxed(),
            Line::Built if is_last => row![
                button(text("Undo all of it").size(ui::SMALL))
                    .padding([4, 10])
                    .style(button::secondary)
                    .on_press(Message::TakeBack),
                hint(
                    button(text("Save as template").size(ui::SMALL))
                        .padding([4, 10])
                        .style(button::secondary)
                        .on_press(Message::SaveTemplate),
                    "The selected widget, or the whole page",
                ),
            ]
            .spacing(8)
            .boxed(),
            Line::Built => space().boxed(),
        }
    }

    fn hello<'a>(&self) -> Element<'a, Message> {
        column![
            text("Say what you want, and watch it being built.").size(ui::BODY),
            text(
                "This starts the AI program that is installed on this computer, with your own sign-in. \
                 It works in the project's file, and every message can be undone as a whole. \
                 Pictures it takes go into ai-pictures beside the project."
            )
            .size(ui::SMALL)
            .style(text::secondary),
            hint(
                button(text("Use a terminal instead").size(ui::SMALL))
                    .padding([4, 10])
                    .style(button::secondary)
                    .on_press(Message::Terminal),
                "Writes AGENTS.md beside the project, so that an AI you start there knows what to do",
            ),
        ]
        .spacing(10)
        .boxed()
    }

    /// What is in the way of sending something.
    fn notice<'a>(&self, program: Program, saved: bool) -> Option<Element<'a, Message>> {
        let act = |label: &'static str, message| {
            button(text(label).size(ui::SMALL)).padding([4, 10]).style(button::secondary).on_press(message)
        };
        let again = || act("Check again", Message::Check);
        let (words, buttons) = match &self.sign_in {
            _ if !saved => (
                "Save the project first: the AI works in its file.".to_string(),
                row![act("Save as…", Message::SaveProject)],
            ),
            None => (format!("Asking {program} whether you are signed in…"), row![]),
            Some(SignIn::Missing) => {
                let more = match program {
                    Program::Codex => " It comes with the ChatGPT app.",
                    _ => "",
                };
                (format!("{program} was not found on this computer.{more}"), row![again()])
            }
            Some(SignIn::None) => (
                format!("{program} is not signed in. Signing in happens in its own window."),
                row![act("Sign in", Message::SignIn), again()],
            ),
            Some(SignIn::Paid(how)) if !self.may_cost => (
                format!("{program} is signed in with: {how}. That is paid for by use, not by a plan."),
                row![
                    act("Sign in with a plan", Message::SignIn),
                    act("Use it anyway", Message::MayCost),
                    again()
                ],
            ),
            // Only before the first message.
            Some(SignIn::Unknown) if self.session.is_none() => (
                match program {
                    Program::OpenCode => {
                        "OpenCode uses the model you chose in it. Some of them are paid for by use.".to_string()
                    }
                    _ => format!("{program} does not say how it is signed in, so this may be paid for by use."),
                },
                row![act("Sign in", Message::SignIn)],
            ),
            Some(SignIn::Plan(plan)) if self.session.is_none() => {
                (format!("Signed in with your plan: {plan}"), row![])
            }
            _ => return None,
        };
        Some(
            column![text(words).size(ui::SMALL).style(text::secondary), buttons.spacing(8)]
                .spacing(6)
                .boxed(),
        )
    }

    /// Asks what is to become of a change the person made meanwhile.
    pub fn question<'a>(&self) -> Option<Element<'a, Message>> {
        let act = |label: &'static str, message| button(text(label).size(ui::BODY)).padding([4, 10]).on_press(message);
        self.question.then(|| {
            let line = row![
                icon::bot().size(ui::TITLE),
                text("The AI is still working on this project, and you just changed it.").size(ui::BODY).width(Fill),
                act("Stop the AI, keep my change", Message::KeepMine),
                act("Undo my change", Message::LetItWork).style(button::secondary),
            ];
            container(line.spacing(12).align_y(Center))
                .padding([8, 16])
                .width(Fill)
                .style(|theme: &Theme| {
                    container::Style::default().background(theme.palette().warning.base.color.scale_alpha(0.14))
                })
                .boxed()
        })
    }
}
