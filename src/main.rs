use std::process::ExitCode;

fn main() -> ExitCode {
    let source = r#"
def note(slot, title) {
  return section(class="note") {
    h2 { title }
    slot
  }
}

h1 { "へっだー" }

p {
  "これは通常の段落"
}

note(title="補足") {
  p { "ここは差し込み本文" }
}
"#;

    let compiled = match mixmark::compile(source) {
        Ok(compiled) => compiled,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    for warning in compiled.warnings() {
        eprintln!("{}", compiled.format_warning(warning));
    }

    match compiled.render_html() {
        Ok(html) => {
            println!("{html}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
