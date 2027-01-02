//! One program for all tests, because finding how a hand holds a grip takes most of their time and is only done once in a
//! program.

#[path = "../examples/judge/arranged.rs"]
mod arranged;
#[path = "../examples/judge/grips.rs"]
mod grips;
#[path = "../examples/judge/heard.rs"]
mod heard;
#[path = "../examples/judge/judged.rs"]
mod judged;
#[path = "../examples/judge/person.rs"]
mod person;
#[path = "../examples/judge/score.rs"]
mod score;
#[path = "../examples/judge/short.rs"]
mod short;
#[path = "../examples/judge/songs.rs"]
mod songs;
#[path = "../examples/judge/version.rs"]
mod version;

mod analysis;
mod complaints;
mod ease;
mod golden;
mod levels;
mod notation;
mod proposals;
mod session;
mod texts;
