//! How a program reaches the resident service: the lease that names it, the HTTP they speak, the proof that it is the service,
//! the form of a command line sent to it, and the program that sends one. The service and its clients share this.

pub mod command;
pub mod files;
pub mod front;
pub mod http;
pub mod lease;
pub mod proof;
