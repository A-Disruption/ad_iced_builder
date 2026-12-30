//! The project's logic: what it keeps, what happens to it, and running it in
//! the preview.

pub mod check;
pub mod flows;
pub mod parts;
pub mod project;
pub mod run;
pub mod script;
mod stand_ins;

pub use run::Run;

#[cfg(test)]
mod tests;
