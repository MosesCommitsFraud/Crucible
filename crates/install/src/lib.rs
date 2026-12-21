//! The agents' programs themselves: how they came to this computer, whether there is a newer version, and what
//! updates or installs them. An update always goes through the tool that installed the program. Where Crucible
//! cannot tell or may not do it, there is only the command to run by hand.

mod newest;
mod programs;
mod run;
mod version;
mod way;

pub use newest::newest;
pub use programs::{PROGRAMS, Program, program};
pub use run::{Run, run};
pub use version::newer;
pub use way::{Found, look};
