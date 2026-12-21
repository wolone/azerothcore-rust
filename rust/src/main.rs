use acore_world_spawns::{
    load_creature_models, load_spawn_choices, load_spawns, CreatureModel, Spawn, SpawnChoice,
    ViewArea,
};
use serde::Serialize;
use sqlx::{mysql::MySqlConnectOptions, ConnectOptions};
use std::{
    env,
    error::Error,
    io::{self, Write},
    process::ExitCode,
};

const USAGE: &str = concat!(
    "Usage: acore-world-spawns <MAP_ID> [--choices] [--models] [--near X Y RADIUS]\n",
    "Set ACORE_WORLD_DATABASE_URL to a migrated world database.",
);
struct Args {
    map: u16,
    choices: bool,
    models: bool,
    near: Option<ViewArea>,
}

#[derive(Serialize)]
struct SpawnOutput<'a> {
    #[serde(flatten)]
    spawn: &'a Spawn,
    #[serde(skip_serializing_if = "Option::is_none")]
    choices: Option<&'a [SpawnChoice]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    models: Option<&'a [CreatureModel]>,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Option<Args>, &'static str> {
    let arg = args.next().ok_or("a map ID is required")?;
    let option = args.next();
    if matches!(arg.as_str(), "-h" | "--help") && option.is_none() {
        return Ok(None);
    }
    let map = arg
        .parse()
        .map_err(|_| "map ID must be an integer from 0 to 65535")?;
    let mut choices = false;
    let mut models = false;
    let mut near = None;
    let mut options = option.into_iter().chain(args);
    while let Some(flag) = options.next() {
        match flag.as_str() {
            "--choices" if !choices => choices = true,
            "--models" if !models => models = true,
            "--near" if near.is_none() => {
                let mut coordinate = || {
                    options
                        .next()
                        .and_then(|value| value.parse().ok())
                        .ok_or("--near requires X Y RADIUS")
                };
                near = Some(
                    ViewArea::new(coordinate()?, coordinate()?, coordinate()?)
                        .ok_or("--near requires finite coordinates and a non-negative radius")?,
                );
            }
            _ => return Err("unknown or repeated option"),
        }
    }
    Ok(Some(Args {
        map,
        choices,
        models,
        near,
    }))
}

fn write_spawn(out: &mut impl Write, row: &SpawnOutput<'_>) -> io::Result<()> {
    serde_json::to_writer(&mut *out, row)?;
    writeln!(out)
}

async fn run(args: Args) -> Result<(), Box<dyn Error>> {
    let url = env::var("ACORE_WORLD_DATABASE_URL")
        .map_err(|_| "set ACORE_WORLD_DATABASE_URL to a MySQL world database URL")?;
    let options = url
        .parse::<MySqlConnectOptions>()
        .map_err(|_| "ACORE_WORLD_DATABASE_URL is not a valid MySQL connection URL")?;
    let mut db = options
        .connect()
        .await
        .map_err(|e| format!("could not connect to the world database: {e}"))?;

    let rows = load_spawns(&mut db, args.map)
        .await
        .map_err(|e| format!("world query failed (expected creature.id): {e}"))?;
    let choices = if args.choices {
        let groups = load_spawn_choices(&mut db, args.map)
            .await
            .map_err(|e| format!("spawn choices query failed (expected spawn_entry): {e}"))?;
        Some(groups)
    } else {
        None
    };

    let models = if args.models {
        Some(
            load_creature_models(&mut db, args.map)
                .await
                .map_err(|e| format!("model query failed (expected creature_template_model): {e}"))?,
        )
    } else {
        None
    };

    let mut out = io::BufWriter::new(io::stdout().lock());
    for spawn in &rows {
        if args
            .near
            .is_some_and(|area| !area.contains(spawn.x, spawn.y))
        {
            continue;
        }
        let entries = choices
            .as_ref()
            .map(|groups| groups.get(&spawn.guid).map_or(&[][..], Vec::as_slice));
        let displays = models
            .as_ref()
            .map(|groups| groups.get(&spawn.entry).map_or(&[][..], Vec::as_slice));
        let row = SpawnOutput {
            spawn,
            choices: entries,
            models: displays,
        };
        write_spawn(&mut out, &row)?;
    }
    out.flush()?;
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match parse_args(env::args().skip(1)) {
        Ok(None) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Some(args)) => match run(args).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Error: {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("Error: {e}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_cli_arguments() {
        let parse = |args: &[&str]| parse_args(args.iter().map(|arg| (*arg).to_owned()));
        assert!(matches!(parse(&["--help"]), Ok(None)));
        let default = parse(&["0"]).unwrap().unwrap();
        assert_eq!(default.map, 0);
        assert!(!default.choices);
        assert!(!default.models);
        assert!(default.near.is_none());
        let explicit = parse(&["65535", "--choices"]).unwrap().unwrap();
        assert_eq!(explicit.map, u16::MAX);
        assert!(explicit.choices);
        assert!(parse(&[]).is_err());
        assert!(parse(&["65536"]).is_err());
        assert!(parse(&["-1"]).is_err());
        assert!(parse(&["1", "2"]).is_err());
        assert!(parse(&["1", "--choices", "--choices"]).is_err());
        assert!(parse(&["1", "--models"]).unwrap().unwrap().models);
        assert!(parse(&["1", "--models", "--models"]).is_err());
        assert!(parse(&["1", "--near", "0", "1"]).is_err());
        assert!(parse(&["1", "--near", "0", "1", "-2"]).is_err());
        assert!(parse(&["1", "--near", "NaN", "1", "2"]).is_err());

        let nearby = parse(&["1", "--near", "-4", "5", "0", "--choices"])
            .unwrap()
            .unwrap();
        assert!(nearby.choices);
        assert!(nearby.near.unwrap().contains(-4.0, 5.0));
    }

    #[test]
    fn writes_one_json_line_per_spawn_with_unicode_names() {
        let mut out = Vec::new();
        let spawn = Spawn::from((42, 7, 1, "守卫\n\"甲\"".into(), -1.5, 2.0, 3.0, 0.5));
        let row = SpawnOutput {
            spawn: &spawn,
            choices: None,
            models: None,
        };
        write_spawn(&mut out, &row).unwrap();
        let line = std::str::from_utf8(&out).unwrap();
        assert!(line.ends_with('\n'));
        assert_eq!(line.lines().count(), 1);
        let value: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "guid": 42, "entry": 7, "map": 1, "name": "守卫\n\"甲\"",
                "x": -1.5, "y": 2.0, "z": 3.0, "orientation": 0.5
            })
        );
    }
}
