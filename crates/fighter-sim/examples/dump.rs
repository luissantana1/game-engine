//! Print the built-in character or stage as a file to start from:
//! `cargo run -p fighter-sim --example dump -- stage`

fn main() {
    let stage = std::env::args().nth(1).as_deref() == Some("stage");
    let json = if stage {
        fighter_sim::data::to_json(&fighter_sim::default_stage())
    } else {
        fighter_sim::data::to_json(&fighter_sim::default_character())
    };
    print!("{json}");
}
