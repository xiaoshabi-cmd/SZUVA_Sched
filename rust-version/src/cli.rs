//! 手写参数解析：不引入 clap，保持体积与启动开销。

use std::ffi::OsString;
use std::path::PathBuf;

use crate::error::AppError;
use crate::VERSION;

#[derive(Debug, Default)]
pub struct Cli {
    pub input: Option<PathBuf>,
    pub output: Option<PathBuf>,
    pub seed: Option<u64>,
    pub restarts: Option<u32>,
    pub quiet: bool,
    pub init: bool,
    pub init_path: Option<PathBuf>,
    pub help: bool,
    pub version: bool,
}

pub fn parse(args: &[OsString]) -> Result<Cli, AppError> {
    let mut cli = Cli::default();
    let mut iter = args.iter().skip(1).peekable();
    while let Some(raw) = iter.next() {
        let text = raw.to_string_lossy().to_string();
        match text.as_str() {
            "-h" | "--help" => cli.help = true,
            "-V" | "--version" => cli.version = true,
            "--quiet" | "-q" => cli.quiet = true,
            "--init" => {
                cli.init = true;
                if let Some(next) = iter.peek() {
                    let next_text = next.to_string_lossy();
                    if !next_text.starts_with('-') {
                        cli.init_path = Some(PathBuf::from(iter.next().unwrap()));
                    }
                }
            }
            "-o" | "--output" => {
                let value = iter.next().ok_or_else(|| {
                    AppError::with_hint(
                        "参数 -o 需要跟一个输出文件名",
                        "例如：sched 赛程.json -o 结果.xlsx",
                    )
                })?;
                cli.output = Some(PathBuf::from(value));
            }
            "--seed" => {
                let value = iter.next().ok_or_else(|| {
                    AppError::with_hint(
                        "参数 --seed 需要跟一个整数",
                        "例如：sched 赛程.json --seed 42",
                    )
                })?;
                cli.seed = Some(parse_number(value, "--seed")?);
            }
            "--restarts" => {
                let value = iter.next().ok_or_else(|| {
                    AppError::with_hint(
                        "参数 --restarts 需要跟一个整数",
                        "例如：sched 赛程.json --restarts 50",
                    )
                })?;
                cli.restarts = Some(parse_number(value, "--restarts")? as u32);
            }
            other if other.starts_with('-') && other.len() > 1 => {
                return Err(AppError::with_hint(
                    format!("无法识别的参数：{}", other),
                    "运行 sched --help 查看可用参数",
                ));
            }
            _ => {
                if cli.input.is_some() {
                    return Err(AppError::with_hint(
                        "一次只能处理一个配置文件",
                        "若文件名以 - 开头，请改名或使用 -o 指定输出后再运行",
                    ));
                }
                cli.input = Some(PathBuf::from(raw));
            }
        }
    }
    Ok(cli)
}

fn parse_number(value: &OsString, flag: &str) -> Result<u64, AppError> {
    value
        .to_string_lossy()
        .trim()
        .parse::<u64>()
        .map_err(|_| AppError::with_hint(format!("{} 需要一个非负整数", flag), "例如：--seed 42"))
}

pub fn guide() -> String {
    format!(
        r#"赛程编排小工具 v{VERSION}

用法：
  sched 赛程.json                生成同目录下的「赛程_赛程.xlsx」
  sched 赛程.json -o 输出.xlsx   指定输出文件名
  sched --init                   生成带注释的示例配置「示例输入.json」
  sched --seed 42 --restarts 50  换搜索种子、增加重启次数
  sched -q                       静默模式，只输出结果路径

也可以把配置文件直接拖到程序图标上运行。
输入文件是 UTF-8 文本，允许 // 注释和末尾多余的逗号，扩展名不限。

退出码：0 成功（含裁判未排满的警告）、2 输入有误、3 排期不可行、4 写文件失败。
"#
    )
}
