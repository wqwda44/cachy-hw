//! Interactive questionnaire: the user rates each relevant device and a few system checks.

use crate::report::*;
use anyhow::Result;
use dialoguer::{theme::ColorfulTheme, Input, Select};

const SKIP: &str = "не проверял / пропустить";

pub fn rate(report: &mut Report) -> Result<()> {
    let theme = ColorfulTheme::default();

    println!(
        "\nОцените, как работает каждое устройство. Esc или «пропустить», если не проверяли.\n"
    );
    for dev in report.devices.iter_mut().filter(|d| d.category.rateable()) {
        let title = format!(
            "{} · {}{}",
            dev.category.label(),
            dev.display_name(),
            dev.driver
                .as_ref()
                .map(|d| format!(" (драйвер: {d})"))
                .unwrap_or_default()
        );
        for line in &dev.log {
            println!("    журнал ядра: {line}");
        }
        if let Some((status, note)) = ask(&theme, &title)? {
            dev.status = Some(status);
            dev.note = note;
        }
    }

    println!();
    for (id, label) in CHECKS {
        if let Some((status, note)) = ask(&theme, label)? {
            report.checks.push(Check {
                id: id.to_string(),
                status,
                note,
            });
        }
    }

    println!();
    report.overall =
        ask(&theme, "Общее впечатление от CachyOS на этой машине")?.map(|(s, note)| {
            report.comment = note;
            s
        });
    Ok(())
}

fn ask(theme: &ColorfulTheme, title: &str) -> Result<Option<(Status, Option<String>)>> {
    let mut items: Vec<&str> = Status::ALL.iter().map(|s| s.label()).collect();
    items.push(SKIP);
    let Some(choice) = Select::with_theme(theme)
        .with_prompt(title)
        .items(&items)
        .default(0)
        .interact_opt()?
    else {
        return Ok(None);
    };
    let Some(&status) = Status::ALL.get(choice) else {
        return Ok(None);
    };

    let note = if status == Status::Works {
        None
    } else {
        let s: String = Input::with_theme(theme)
            .with_prompt("Что не так? (можно оставить пустым)")
            .allow_empty(true)
            .interact_text()?;
        let s = s.trim().to_string();
        (!s.is_empty()).then_some(s)
    };
    Ok(Some((status, note)))
}
