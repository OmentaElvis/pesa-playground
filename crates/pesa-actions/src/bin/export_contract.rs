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

    let generated_dir = root.join("web/src/lib/generated");
    fs::create_dir_all(&generated_dir)?;
    fs::write(
        generated_dir.join("contract.ts"),
        pesa_actions::ts::generate_typescript(),
    )?;

    println!(
        "Exported {} actions and {} events to {}",
        actions["actions"].as_array().map(Vec::len).unwrap_or(0),
        events["events"].as_array().map(Vec::len).unwrap_or(0),
        schema_dir.display()
    );
    Ok(())
}
