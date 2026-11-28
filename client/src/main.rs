mod ids;
mod journal;
mod probe;
mod rate;
mod report;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use dialoguer::{theme::ColorfulTheme, Confirm};
use report::Report;
use std::fs;
use std::path::PathBuf;

const DEFAULT_SERVER: &str = "https://cachy-hw.cachy-hw-server.workers.dev";

#[derive(Parser)]
#[command(version, about = "Анонимные отчёты о совместимости железа с CachyOS")]
struct Cli {
    /// Адрес сервера (или переменная CACHY_HW_SERVER)
    #[arg(long, global = true, env = "CACHY_HW_SERVER", default_value = DEFAULT_SERVER)]
    server: String,

    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Показать, что будет собрано, ничего не отправляя
    Probe {
        /// Вывести в JSON
        #[arg(long)]
        json: bool,
    },
    /// Собрать данные, оценить устройства и отправить отчёт
    Report {
        /// Сохранить отчёт в файл вместо отправки
        #[arg(long)]
        save: Option<PathBuf>,
        /// Не спрашивать подтверждение перед отправкой
        #[arg(short, long)]
        yes: bool,
    },
    /// Отправить ранее сохранённый отчёт
    Submit { file: PathBuf },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Cmd::Probe { json } => {
            let r = probe::probe();
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                print_summary(&r);
            }
        }
        Cmd::Report { save, yes } => {
            let mut r = probe::probe();
            print_summary(&r);
            rate::rate(&mut r)?;
            if !r.devices.iter().any(|d| d.status.is_some())
                && r.checks.is_empty()
                && r.overall.is_none()
            {
                bail!("Нет ни одной оценки, отправлять нечего.");
            }
            if let Some(path) = save {
                fs::write(&path, serde_json::to_string_pretty(&r)?)?;
                println!("Отчёт сохранён в {}", path.display());
                return Ok(());
            }
            println!("\nБудет отправлено:\n{}", serde_json::to_string_pretty(&r)?);
            if !yes
                && !Confirm::with_theme(&ColorfulTheme::default())
                    .with_prompt(format!("Отправить отчёт на {}?", cli.server))
                    .default(true)
                    .interact()?
            {
                println!("Отменено.");
                return Ok(());
            }
            submit(&cli.server, &r)?;
        }
        Cmd::Submit { file } => {
            let text = fs::read_to_string(&file)
                .with_context(|| format!("не читается {}", file.display()))?;
            let r: Report =
                serde_json::from_str(&text).context("файл не похож на отчёт cachy-hw")?;
            submit(&cli.server, &r)?;
        }
    }
    Ok(())
}

fn submit(server: &str, r: &Report) -> Result<()> {
    let url = format!("{}/api/reports", server.trim_end_matches('/'));
    let resp: serde_json::Value = match ureq::post(&url).send_json(r) {
        Ok(resp) => resp.into_json()?,
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            bail!("сервер ответил {code}: {body}");
        }
        Err(e) => return Err(e).context("не удалось связаться с сервером"),
    };
    let link = resp["url"].as_str().map(String::from).unwrap_or_else(|| {
        format!(
            "{}/r/{}",
            server.trim_end_matches('/'),
            resp["id"].as_str().unwrap_or("?")
        )
    });
    println!("Спасибо! Отчёт: {link}");
    Ok(())
}

fn print_summary(r: &Report) {
    let m = &r.machine;
    let s = &r.system;
    let model = m.version.as_deref().or(m.product.as_deref());
    let name = match (m.vendor.as_deref(), model) {
        // "LENOVO" + "Lenovo V14 G2 ALC" -> just the model.
        (Some(v), Some(md)) if md.to_lowercase().starts_with(&v.to_lowercase()) => md.to_string(),
        (v, md) => [v, md].into_iter().flatten().collect::<Vec<_>>().join(" "),
    };
    println!(
        "Машина:  {} ({})",
        if name.is_empty() {
            "неизвестно"
        } else {
            &name
        },
        m.chassis.as_deref().unwrap_or("?")
    );
    println!(
        "CPU:     {} [{}]",
        s.cpu_model.as_deref().unwrap_or("?"),
        s.x86_level.as_deref().unwrap_or("?")
    );
    println!(
        "Ядро:    {} ({})",
        s.kernel,
        s.kernel_package.as_deref().unwrap_or("?")
    );
    println!(
        "Сессия:  {} / {}",
        s.desktop.as_deref().unwrap_or("?"),
        s.session_type.as_deref().unwrap_or("?")
    );
    println!("\nУстройства:");
    for d in &r.devices {
        println!(
            "  {:<18} {:<14} {}{}",
            d.category.label(),
            d.key(),
            d.display_name(),
            d.driver
                .as_ref()
                .map(|x| format!("  [{x}]"))
                .unwrap_or_default()
        );
        for line in &d.log {
            println!("  {:<18} ! {line}", "");
        }
    }
}
