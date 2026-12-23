use std::fs;
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let root = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    let schema_dir = root.join("schema");
    fs::create_dir_all(&schema_dir)?;

    let actions = pesa_actions::schema::action_contract_json();
    let events = pesa_actions::schema::event_contract_json();

    fs::write(
        schema_dir.join("actions.json"),
        serde_json::to_string_pretty(&actions)? + "\n",
    )?;
    fs::write(
        schema_dir.join("events.json"),
        serde_json::to_string_pretty(&events)? + "\n",
    )?;

    let generated = pesa_actions::ts::generate_typescript();
    for path in [
        "web/src/lib/generated/contract.ts",
        "packages/client/src/generated/contract.ts",
    ] {
        let generated_dir = root
            .join(path)
            .parent()
            .expect("generated path parent")
            .to_path_buf();
        fs::create_dir_all(&generated_dir)?;
        fs::write(root.join(path), &generated)?;
    }

    println!(
        "Exported {} actions and {} events to {}",
        actions["actions"].as_array().map(Vec::len).unwrap_or(0),
        events["events"].as_array().map(Vec::len).unwrap_or(0),
        schema_dir.display()
    );
    Ok(())
}
