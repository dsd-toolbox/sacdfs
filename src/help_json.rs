// SPDX-License-Identifier: GPL-3.0-or-later
//! `sacdfs --help-json`: every option of the command line as one JSON document, for front ends
//! (#808). It is made from the same clap definitions as `--help`, so the two cannot drift.

use clap::{Arg, ArgAction, Command};
use serde_json::{Value, json};

/// The version of the document's layout; a change that breaks a reader raises it.
pub const SCHEMA: u32 = 1;

fn kind(a: &Arg) -> &'static str {
    if a.is_positional() {
        return "positional";
    }
    match a.get_action() {
        ArgAction::SetTrue | ArgAction::SetFalse => "flag",
        ArgAction::Count => "count",
        _ if a.get_num_args().is_some_and(|r| r.min_values() == 0) => "optional-value",
        _ => "value",
    }
}

fn option(a: &Arg) -> Value {
    let text = a.get_long_help().or_else(|| a.get_help()).map(ToString::to_string);
    let allowed: Vec<String> = a
        .get_possible_values()
        .iter()
        .filter(|v| !v.is_hide_set())
        .map(|v| v.get_name().to_owned())
        .collect();
    let defaults: Vec<String> =
        a.get_default_values().iter().map(|d| d.to_string_lossy().into_owned()).collect();
    let value_names: Vec<String> =
        a.get_value_names().unwrap_or_default().iter().map(|n| n.to_string()).collect();
    json!({
        "id": a.get_id().as_str(),
        "long": a.get_long(),
        "short": a.get_short().map(String::from),
        "type": kind(a),
        "value_name": value_names.first(),
        "default": defaults.first(),
        "allowed_values": allowed,
        "required": a.is_required_set(),
        "hidden": a.is_hide_set(),
        "description": text,
    })
}

/// The document for `cmd`: its options in clap's order, with the ones `--help` leaves out
/// marked `"hidden": true`.
pub fn document(cmd: &Command) -> Value {
    let mut cmd = cmd.clone();
    cmd.build();
    let options: Vec<Value> = cmd
        .get_arguments()
        .filter(|a| !matches!(a.get_id().as_str(), "help" | "version"))
        .map(option)
        .collect();
    json!({
        "schema": SCHEMA,
        "name": cmd.get_name(),
        "version": cmd.get_version(),
        "about": cmd.get_about().map(ToString::to_string),
        "options": options,
    })
}

/// The document as text, ending in a newline.
pub fn render(cmd: &Command) -> String {
    let mut s = serde_json::to_string_pretty(&document(cmd)).unwrap_or_default();
    s.push('\n');
    s
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn describes_flags_values_and_defaults() {
        let cmd = Command::new("x")
            .version("1.2")
            .arg(Arg::new("src"))
            .arg(
                Arg::new("fmt")
                    .long("format")
                    .short('F')
                    .value_name("LIST")
                    .default_value("dsf")
                    .help("Which."),
            )
            .arg(Arg::new("v").long("verbose").action(ArgAction::Count).help("More."))
            .arg(Arg::new("mode").long("mode").value_parser(["a", "b"]).hide(true));
        let d = document(&cmd);
        assert_eq!(d["schema"], 1);
        assert_eq!(d["version"], "1.2");
        let o = d["options"].as_array().unwrap();
        let by = |id: &str| o.iter().find(|x| x["id"] == id).unwrap();
        assert_eq!(by("fmt")["default"], "dsf");
        assert_eq!(by("fmt")["short"], "F");
        assert_eq!(by("fmt")["value_name"], "LIST");
        assert_eq!(by("v")["type"], "count");
        assert_eq!(by("src")["type"], "positional");
        assert_eq!(by("mode")["allowed_values"], json!(["a", "b"]));
        assert_eq!(by("mode")["hidden"], true);
        assert!(o.iter().all(|x| x["id"] != "help"));
    }
}
