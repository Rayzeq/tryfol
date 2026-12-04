use std::{
	fmt::Write as _,
	io::{self, Write},
	iter::repeat_n,
	ops::Range,
	process::{Command, ExitCode, Stdio},
};

use gml_parser::{self, Binding, BindingSource, File, Object};
use syn::{Expr, Ident, spanned::Spanned};

enum Item<'a> {
	Property(&'a Ident, &'a Expr),
	Binding(&'a Binding),
	Object(String, &'a Object),
}

struct Printer<'a> {
	source: &'a str,
	position: usize,
	indent: usize,
	output: String,
}

fn main() -> ExitCode {
	let stdin = match io::read_to_string(io::stdin()) {
		Ok(x) => x,
		Err(e) => {
			eprintln!("Couldn't read stdin: {e:?}");
			return ExitCode::FAILURE;
		}
	};

	let file: File = match syn::parse_str(&stdin) {
		Ok(x) => x,
		Err(e) => {
			let start = e.span().start();
			let source = e
				.span()
				.source_text()
				.map(|source| format!("\n  -> {source}"));
			eprintln!(
				"Couldn't parse code: {e} at {}:{}{}",
				start.line,
				start.column,
				source.as_deref().unwrap_or("")
			);
			return ExitCode::FAILURE;
		}
	};
	let mut printer = Printer {
		source: &stdin,
		position: 0,
		indent: 0,
		output: String::new(),
	};

	printer.file(&file);
	print!("{}", printer.output);

	ExitCode::SUCCESS
}

fn range(x: &impl Spanned) -> Range<usize> {
	x.span().byte_range()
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

fn rustfmt_expr(expr: &str) -> String {
	rustfmt(&format!("static x: _ = {expr};\n"))
		.trim_prefix("static x: _ = ")
		.trim_suffix(";\n")
		.to_owned()
}

fn items(object: &Object) -> Vec<(Range<usize>, Item<'_>)> {
	let end = |object: &Object| object.brace.span.close().byte_range().end;
	let mut items = Vec::new();

	for (name, value) in &object.properties {
		items.push((
			range(name).start..range(value).end,
			Item::Property(name, value),
		));
	}
	for binding in &object.bindings {
		let range = range(&binding.target_property).start..range(&binding.source_property).end;
		items.push((range, Item::Binding(binding)));
	}
	for (at, controller) in &object.controllers {
		items.push((
			range(at).start..end(controller),
			Item::Object("@controller ".to_owned(), controller),
		));
	}
	for ((at, setter), child) in &object.children_with_setter {
		items.push((
			range(at).start..end(child),
			Item::Object(format!("@{setter} "), child),
		));
	}
	for child in &object.children {
		items.push((
			range(&child.path).start..end(child),
			Item::Object(String::new(), child),
		));
	}

	items.sort_by_key(|(range, _)| range.start);
	items
}

impl Printer<'_> {
	fn line(&mut self, line: &str) {
		if !line.is_empty() {
			self.output.extend(repeat_n('\t', self.indent));
			self.output.push_str(line);
		}
		self.output.push('\n');
	}

	/// Emits the comments and blank lines found between `self.pos` and `start`.
	fn trivia(&mut self, start: usize) {
		let lines: Vec<&str> = self.source[self.position..start]
			.split('\n')
			.map(str::trim)
			.collect();

		for (i, &line) in lines.iter().enumerate() {
			if i == 0 && !self.output.is_empty() {
				// the first line is what's remaining at the end of the previous parsed line
				// so if it's not empty it can only be a comment
				if !line.is_empty() {
					self.output.pop();
					self.output.push(' ');
					self.output.push_str(line);
					self.output.push('\n');
				}
			} else if !line.is_empty() {
				self.line(line);
			} else if i + 1 < lines.len()
				&& !self.output.is_empty()
				&& !self.output.ends_with("\n\n")
				&& !self.output.ends_with("{\n")
			{
				self.output.push('\n');
			}
		}
		self.position = start;
	}

	fn file(&mut self, file: &File) {
		for import in &file.imports {
			let range = range(import);
			self.trivia(range.start);
			for line in rustfmt(&self.source[range.clone()]).lines() {
				self.line(line);
			}
			self.position = range.end;
		}

		let root = &file.tree;
		self.trivia(range(&root.path).start);
		self.object("", root);
		self.trivia(self.source.len());
	}

	fn object(&mut self, prefix: &str, object: &Object) {
		let open = object.brace.span.open().byte_range();
		let close = object.brace.span.close().byte_range();

		let mut header = format!("{prefix}{}", &self.source[range(&object.path)]);
		if let Some(id) = &object.id {
			let _ = write!(header, " #{id}");
		}
		if !object.classes.is_empty() {
			header.push(' ');
		}
		for class in &object.classes {
			let _ = write!(header, ".{class}");
		}

		let items = items(object);
		if items.is_empty() && self.source[open.end..close.start].trim().is_empty() {
			self.line(&format!("{header} {{}}"));
		} else {
			self.line(&format!("{header} {{"));
			self.position = open.end;
			self.indent += 1;
			for (range, item) in items {
				self.item(range, item);
			}
			self.trivia(close.start);
			while self.output.ends_with("\n\n") {
				self.output.pop(); // no blank line before `}`
			}
			self.indent -= 1;
			self.line("}");
		}
		self.position = close.end;
	}

	fn item(&mut self, r: Range<usize>, item: Item) {
		self.trivia(r.start);

		match item {
			Item::Property(name, value) => {
				self.line(&format!(
					"{name}: {}",
					rustfmt_expr(&self.source[range(value)])
				));
			}
			Item::Binding(Binding {
				target_property,
				invert,
				source_object,
				source_property,
			}) => {
				let mut line = format!("{target_property} <- ");
				if *invert {
					line.push('!');
				}
				let _ = match source_object {
					BindingSource::ById(ident) => write!(line, "{ident}"),
					BindingSource::ByType(ident) => write!(line, "@{ident}"),
					BindingSource::Parent => write!(line, "@parent"),
				};
				let _ = write!(line, ".{source_property}");
				self.line(&line);
			}
			Item::Object(prefix, object) => self.object(&prefix, object),
		}
		self.position = r.end;
	}
}
