use std::path::Path;

use sched::{input, schedule};

#[test]
fn forced_crossings_raise_lower_bound() {
    // 每队 2 场跨区、只有 1 个允许跨区日 → 每队至少 1 场跨区落在计分日。
    // 4 个“被迫人次”最多由 2 场跨区比赛覆盖，所以下界是 2。
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/cross-overflow.json");
    let model = input::load(&path).expect("读取 cross-overflow.json 失败");
    let result = schedule::plan(&model).expect("排期失败");

    assert_eq!(result.lower_bound, 2, "队级鸽笼下界应为 2");
    assert!(
        result.detail.total >= result.lower_bound,
        "实际评分 {} 不应低于下界 {}",
        result.detail.total,
        result.lower_bound
    );
}
