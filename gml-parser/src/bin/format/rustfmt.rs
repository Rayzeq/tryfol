use std::{
	collections::HashMap,
	fmt::Write as _,
	io::Write,
	ops::Range,
	process::{Command, Stdio},
};

use gml_parser::{File, Object};
use proc_macro2::{TokenStream, TokenTree};
use syn::{Expr, Item};

use crate::range;

/// # Returns
///
/// A map of the start offset of each fragment to its formatted code.
pub fn format_fragments(source: &str, file: &File) -> HashMap<usize, String> {
	let mut exprs = Vec::new();
	collect_exprs(&file.tree, &mut exprs);

	let imports = file.imports.iter().map(|i| ("", range(i), ""));
	let exprs = exprs
		.into_iter()
		.map(|e| ("static X: () = ", range(e), ";"));

	let mut starts = Vec::new();
	let mut code = String::new();
	for (before, range, after) in imports.chain(exprs) {
		let fragment = &source[range.clone()];
		if fragment.parse().is_ok_and(has_multiline_literal) {
			continue; // will be copied verbatim
		}
		starts.push(range.start);
		// the blank line stops rustfmt from reordering imports across fragments
		let _ = write!(code, "{before}{fragment}{after}\n\n");
	}

	let output = rustfmt(&code);
	let parsed = match syn::parse_file(&output) {
		Ok(x) if x.items.len() == starts.len() => x,
		_ => {
			eprintln!("Couldn't split rustfmt's output");
			return HashMap::new();
		}
	};

	starts
		.into_iter()
		.zip(&parsed.items)
		.map(|(start, item)| {
			let range = match item {
				Item::Static(s) => range(&s.expr),
				other => range(other),
			};
			(start, dedent(&output, range))
		})
		.collect()
}

fn collect_exprs<'a>(object: &'a Object, exprs: &mut Vec<&'a Expr>) {
	exprs.extend(object.properties.values());
	exprs.extend(object.signal_handlers.iter().map(|s| &s.body));
	for (_, controller) in &object.controllers {
		collect_exprs(controller, exprs);
	}
	for child in object.children_with_setter.values() {
		collect_exprs(child, exprs);
	}
	for child in &object.children {
		collect_exprs(child, exprs);
	}
}

/// Re-indenting these would change the string's contents.
fn has_multiline_literal(tokens: TokenStream) -> bool {
	tokens.into_iter().any(|token| match token {
		TokenTree::Literal(literal) => literal.to_string().contains('\n'),
		TokenTree::Group(group) => has_multiline_literal(group.stream()),
		_ => false,
	})
}

fn rustfmt(code: &str) -> String {
	let mut child = match Command::new("rustfmt")
		.args(["--edition", "2024", "--config", "hard_tabs=true"])
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.spawn()
	{
		Ok(x) => x,
		Err(e) => {
			eprintln!("Couldn't run rustfmt: {e:?}");
			return code.to_owned();
		}
	};
	if let Err(e) = child
		.stdin
		.take()
		.expect("stdin should be set")
		.write_all(code.as_bytes())
	{
		eprintln!("Couldn't write code to rustfmt: {e:?}");
		return code.to_owned();
	}
	let output = match child.wait_with_output() {
		Ok(x) => x,
		Err(e) => {
			eprintln!("Couldn't get result from rustfmt: {e:?}");
			return code.to_owned();
		}
	};
	if !output.status.success() {
		eprintln!("rustfmt failed ({})", output.status);
		return code.to_owned();
	}

	match String::from_utf8(output.stdout) {
		Ok(x) => x,
		Err(e) => {
			eprintln!("rustfmt returned non utf8 data: {e:?}");
			code.to_owned()
		}
	}
}

/// Remove the indentation if rustfmt formatted something as:
/// ```rs
/// static X: () =
///     some_object::with_a_long_name(first_argument)
///         .and_then_a_long_method_call(second_argument);
/// ```
fn dedent(code: &str, range: Range<usize>) -> String {
	let fragment = &code[range.clone()];
	if code[..range.start].ends_with('\t') {
		fragment.replace("\n\t", "\n")
	} else {
		fragment.to_owned()
	}
}
