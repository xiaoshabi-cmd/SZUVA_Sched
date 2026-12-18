//! 命令行入口：解析参数 → 读取配置 → 排期 → 裁判 → 导出 → 打印摘要。

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

use sched::cli;
use sched::error::{AppError, EXIT_INFEASIBLE, EXIT_INPUT, EXIT_IO, EXIT_OK};
use sched::export;
use sched::input;
use sched::referee;
use sched::schedule;

fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let args: Vec<OsString> = std::env::args_os().collect();
    let parsed = match cli::parse(&args) {
        Ok(value) => value,
        Err(err) => {
            print_error(&err);
            return EXIT_INPUT;
        }
    };

    if parsed.help {
        println!("{}", cli::guide());
        return EXIT_OK;
    }
    if parsed.version {
        println!("sched {}", sched::VERSION);
        return EXIT_OK;
    }
    if parsed.init {
        let path = parsed
            .init_path
            .clone()
            .unwrap_or_else(|| PathBuf::from("示例输入.json"));
        return match std::fs::write(&path, input::template()) {
            Ok(()) => {
                println!("已生成示例配置：{}", path.display());
                println!(
                    "把队伍、赛区与日期改成实际安排后，运行：sched {}",
                    path.display()
                );
                EXIT_OK
            }
            Err(err) => {
                print_error(&AppError::from(err));
                EXIT_IO
            }
        };
    }

    let Some(input_path) = parsed.input.clone() else {
        println!("{}", cli::guide());
        pause();
        return EXIT_OK;
    };

    match execute(&parsed, &input_path) {
        Ok(()) => EXIT_OK,
        Err((code, err)) => {
            print_error(&err);
            if !parsed.quiet {
                pause();
            }
            code
        }
    }
}

fn execute(parsed: &cli::Cli, input_path: &Path) -> Result<(), (i32, AppError)> {
    let mut model = input::load(input_path).map_err(|err| (EXIT_INPUT, err))?;
    // 命令行参数覆盖 JSON 里的同名选项。
    if let Some(seed) = parsed.seed {
        model.options.seed = seed;
    }
    if let Some(restarts) = parsed.restarts {
        model.options.restarts = restarts.clamp(1, 500);
    }
    if !parsed.quiet {
        for warning in &model.warnings {
            eprintln!("注意：{}", warning);
        }
    }
    let result = schedule::plan(&model).map_err(|err| (EXIT_INFEASIBLE, err))?;
    let referees = referee::assign_all(&model, &result.assign);

    let output = parsed
        .output
        .clone()
        .unwrap_or_else(|| default_output(input_path));
    export::write_workbook(&model, &result, &referees, &output).map_err(|err| (EXIT_IO, err))?;

    if parsed.quiet {
        println!("{}", output.display());
    } else {
        print_summary(&model, &result, &referees, &output);
    }
    Ok(())
}

fn default_output(input: &Path) -> PathBuf {
    let stem = input
        .file_stem()
        .map(|value| value.to_string_lossy().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "赛程".to_string());
    let filename = format!("{}_赛程.xlsx", stem);
    match input.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.join(filename),
        _ => PathBuf::from(filename),
    }
}

fn print_summary(
    model: &sched::model::Model,
    result: &schedule::ScheduleResult,
    referees: &referee::RefereeResult,
    output: &Path,
) {
    println!("赛事：{}", model.name);
    println!(
        "比赛：{} 场，分布在 {} 个比赛日、{} 块场地",
        model.matches.len(),
        model.days.len(),
        model.venues.len()
    );
    println!(
        "评分：{} 分（计分日跨赛区 {} 人次，理论下界 {} 分）",
        result.detail.total, result.detail.cross_total, result.lower_bound
    );
    println!(
        "裁判：{} 支队伍共 {} 人次，人均 {}-{} 场",
        model.teams.len(),
        referees.total_assignments,
        referees.min_load(),
        referees.max_load()
    );
    for warning in &result.warnings {
        eprintln!("注意：{}", warning);
    }
    let expeditions = referees
        .source
        .iter()
        .filter(|source| **source == "远征")
        .count();
    if expeditions > 0 {
        eprintln!(
            "注意：{} 场比赛安排了跨赛区（远征）裁判，已在赛程明细中标注",
            expeditions
        );
    }
    if !referees.unfilled.is_empty() {
        eprintln!(
            "注意：{} 场比赛的裁判未排满，已在「裁判统计」工作表列出原因",
            referees.unfilled.len()
        );
        for item in referees.unfilled.iter().take(3) {
            eprintln!(
                "  - {}（{}）：{}",
                model.match_label(item.match_id),
                item.reason,
                if item.missing == 2 {
                    "缺 2 人"
                } else {
                    "缺 1 人"
                }
            );
        }
    }
    println!("输出：{}", output.display());
}

fn print_error(err: &AppError) {
    eprintln!("错误：{}", err.message);
    if !err.hint.is_empty() {
        eprintln!("建议：{}", err.hint);
    }
}

fn pause() {
    eprintln!();
    eprint!("按回车键退出...");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
}
