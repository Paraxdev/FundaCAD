//! Node Bodies' logic guest held to its own rules: the node rules and press machine its crate compiles to wasm,
//! included here so the tests drive both the wasm and the functions it is built from.

#[path = "form_tests.rs"]
mod form_tests;
#[path = "guest_tests.rs"]
mod guest_tests;
#[path = "organic_tests.rs"]
mod tests;

#[path = "../../../../../plugins/FundaCAD.Organic/logic-rs/src/form.rs"]
#[allow(dead_code)]
mod form;
#[path = "../../../../../plugins/FundaCAD.Organic/logic-rs/src/session.rs"]
#[allow(dead_code)]
mod session;
