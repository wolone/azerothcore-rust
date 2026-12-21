use acore_world_spawns::{Spawn, ViewArea, VisibilityTracker};
use serde::Serialize;
use std::{
    env,
    error::Error,
    fs::File,
    io::{self, BufRead, BufWriter, Write},
};

#[derive(Serialize)]
struct Frame {
    frame: usize,
    position: [f32; 2],
    entered: Vec<u32>,
    left: Vec<u32>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    const USAGE: &str = "usage: map_replay <MAP_ID> <RADIUS> <ROUTE_JSON> < spawns.jsonl";
    let map: u16 = args.next().ok_or(USAGE)?.parse()?;
    let radius: f32 = args.next().ok_or(USAGE)?.parse()?;
    let route_path = args.next().ok_or(USAGE)?;
    if args.next().is_some() {
        return Err(USAGE.into());
    }
    let route: Vec<[f32; 2]> = serde_json::from_reader(File::open(route_path)?)?;
    if route.is_empty() {
        return Err("route must contain at least one [x, y] waypoint".into());
    }
    let areas: Vec<_> = route
        .iter()
        .map(|&[x, y]| ViewArea::new(x, y, radius))
        .collect::<Option<_>>()
        .ok_or("invalid waypoint coordinates or radius")?;
    let spawns: Vec<Spawn> = io::stdin()
        .lock()
        .lines()
        .map(|line| serde_json::from_str(&line?).map_err(Into::into))
        .collect::<Result<_, Box<dyn Error>>>()?;

    let mut tracker = VisibilityTracker::new(map);
    let mut out = BufWriter::new(io::stdout().lock());
    for (frame, (position, area)) in route.into_iter().zip(areas).enumerate() {
        let delta = tracker.update(area, &spawns);
        let record = Frame {
            frame,
            position,
            entered: delta.entered,
            left: delta.left,
        };
        serde_json::to_writer(&mut out, &record)?;
        writeln!(out)?;
    }
    out.flush()?;
    Ok(())
}
