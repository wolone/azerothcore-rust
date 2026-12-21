use serde::Serialize;
use sqlx::{mysql::MySqlConnectOptions, ConnectOptions, MySqlConnection};
use std::{
    env,
    error::Error,
    io::{self, Write},
    process::ExitCode,
};

const USAGE: &str = concat!(
    "Usage: acore-world-spawns <MAP_ID>\n",
    "Set ACORE_WORLD_DATABASE_URL to a migrated world database.",
);
const QUERY: &str = "
    SELECT c.guid, c.id, c.map, t.name, c.position_x, c.position_y, c.position_z, c.orientation
    FROM creature AS c
    INNER JOIN creature_template AS t ON t.entry = c.id
    WHERE c.map = ?
    ORDER BY c.guid
";

type SpawnRow = (u32, u32, u16, String, f32, f32, f32, f32);

#[derive(Serialize)]
struct Spawn {
    guid: u32,
    entry: u32,
    map: u16,
    name: String,
    x: f32,
    y: f32,
    z: f32,
    orientation: f32,
}

fn parse_map(mut args: impl Iterator<Item = String>) -> Result<Option<u16>, &'static str> {
    let arg = args.next().ok_or("a map ID is required")?;
    if args.next().is_some() {
        return Err("expected exactly one argument");
    }
    if matches!(arg.as_str(), "-h" | "--help") {
        return Ok(None);
    }
    arg.parse()
        .map(Some)
        .map_err(|_| "map ID must be an integer from 0 to 65535")
}

fn write_spawn(
    out: &mut impl Write,
    (guid, entry, map, name, x, y, z, orientation): SpawnRow,
) -> io::Result<()> {
    let spawn = Spawn {
        guid,
        entry,
        map,
        name,
        x,
        y,
        z,
        orientation,
    };
    serde_json::to_writer(&mut *out, &spawn)?;
    writeln!(out)
}

async fn run(map: u16) -> Result<(), Box<dyn Error>> {
    let url = env::var("ACORE_WORLD_DATABASE_URL")
        .map_err(|_| "set ACORE_WORLD_DATABASE_URL to a MySQL world database URL")?;
    let options = url
        .parse::<MySqlConnectOptions>()
        .map_err(|_| "ACORE_WORLD_DATABASE_URL is not a valid MySQL connection URL")?;
    let mut db: MySqlConnection = options
        .connect()
        .await
        .map_err(|e| format!("could not connect to the world database: {e}"))?;

    let rows = sqlx::query_as::<_, SpawnRow>(QUERY)
        .bind(map)
        .fetch_all(&mut db)
        .await
        .map_err(|e| format!("world query failed (expected creature.id): {e}"))?;

    let mut out = io::BufWriter::new(io::stdout().lock());
    for row in rows {
        write_spawn(&mut out, row)?;
    }
    out.flush()?;
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match parse_map(env::args().skip(1)) {
        Ok(None) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Some(map)) => match run(map).await {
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
        let parse = |args: &[&str]| parse_map(args.iter().map(|arg| (*arg).to_owned()));
        assert_eq!(parse(&["--help"]), Ok(None));
        assert_eq!(parse(&["0"]), Ok(Some(0)));
        assert_eq!(parse(&["65535"]), Ok(Some(u16::MAX)));
        assert!(parse(&[]).is_err());
        assert!(parse(&["65536"]).is_err());
        assert!(parse(&["-1"]).is_err());
        assert!(parse(&["1", "2"]).is_err());
    }

    #[test]
    fn writes_one_json_line_per_spawn_with_unicode_names() {
        let mut out = Vec::new();
        let row = (42, 7, 1, "守卫\n\"甲\"".into(), -1.5, 2.0, 3.0, 0.5);
        write_spawn(&mut out, row).unwrap();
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
