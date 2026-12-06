//! Ceasefire Line CLI: balance and asset tools on top of the rules core.

mod ai_vs_ai;
mod assets_check;
mod balance;
mod battles;
mod build_scenario;
mod check_data;
mod combat_matrix;
mod historical_sim;
mod ojson;
mod package;
mod script;
mod strike_diagnostics;
mod supply_reach;
mod tactical_sim;
mod tournament;
mod tutorial;

use std::process::ExitCode;

fn usage() -> String {
    "usage:\n  sim combat-matrix [--data DIR] [--runs N] [--seed S] [--strength N] [--readiness PCT]\n  \
     sim assets-check [--assets DIR] [--data DIR] [--report FILE] [--fix]\n  \
     sim balance [--data DIR] [--runs N] [--seed S] [--report FILE]\n  \
     sim ai-vs-ai [--data DIR] [--scenario ID] [--runs N] [--seed S] [--report FILE] [--json FILE]\n    [--players v1,v1] [--fog] [--fog-full-info SIDE] [--variant NAME,..] [--set section.key=JSON] [--variance binomial|sc] [--watch c,r;c,r] [--watch-nation NATION] [--canal-audit COL,ROW:FORMATION] [--dump-battles DIR] [--difficulty SIDE:green|novice|intermediate|veteran|expert]\n    [--ai-set SIDE:section.key=JSON]  (data/ai.json value for SIDE's AI only, v1 or v2, repeatable; e.g. a bold player 0:attack.nm_weight=0)\n    [--difficulty-file FILE]  (levels of --difficulty from a variant file, e.g. data/difficulty-variants/2026-11-30.json; a level's ai_nm_weight goes to the AI side, v1 or v2)\n    [--difficulty-scale-easy SIDE:X]  (the side's scenario difficulty_scale_easy replaced, for tuning)\n  \
     sim supply-reach [--data DIR] [--scenario ID] [--side N] [--min S]\n  \
     sim check-data [--data DIR]\n  \
     sim package export ID [--data DIR] [--out FILE] [--revision N]  (scenario package ZIP)\n  \
     sim package verify FILE [--data DIR]\n  \
     sim package import FILE [--data DIR] [--out DIR] [--replace]\n  \
     sim build-scenario [--data DIR] [--check] [ID ..]\n  \
     sim tutorial [--data DIR] [--lesson ID | --balance ID --runs N --seed S --json FILE --report FILE]\n  \
     sim tournament [--data DIR] [--scenarios a,b] [--candidates N] [--games N] [--rounds N] [--spread X] [--seed S] [--out FILE] [--report FILE]\n  \
     sim tactical-battle [--battle data/tactical/tel_faher67] [--games 200] [--mode igougo|alternating] [--report FILE] [--json FILE]\n  \
     sim tactical --snapshots DIR [--games N] [--limit M] [--mode alternating|igougo|both] [--report FILE] [--json FILE]"
        .to_owned()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("combat-matrix") => {
            combat_matrix::parse_options(&args[1..]).and_then(|o| combat_matrix::combat_matrix(&o))
        }
        Some("balance") => balance::parse_options(&args[1..]).and_then(|o| balance::run(&o)),
        Some("ai-vs-ai") => ai_vs_ai::parse_options(&args[1..]).and_then(|o| ai_vs_ai::run(&o)),
        Some("tournament") => {
            tournament::parse_options(&args[1..]).and_then(|o| tournament::run(&o))
        }
        Some("check-data") => {
            check_data::parse_options(&args[1..]).and_then(|o| check_data::run(&o))
        }
        Some("package") => package::parse_options(&args[1..]).and_then(|o| package::run(&o)),
        Some("build-scenario") => {
            build_scenario::parse_options(&args[1..]).and_then(|o| build_scenario::run(&o))
        }
        Some("tactical-battle") => {
            historical_sim::parse_options(&args[1..]).and_then(|o| historical_sim::run(&o))
        }
        Some("tactical") => {
            tactical_sim::parse_options(&args[1..]).and_then(|o| tactical_sim::run(&o))
        }
        Some("tutorial") => tutorial::parse_options(&args[1..]).and_then(|o| tutorial::run(&o)),
        Some("supply-reach") => {
            supply_reach::parse_options(&args[1..]).and_then(|o| supply_reach::run(&o))
        }
        Some("assets-check") => {
            assets_check::parse_options(&args[1..]).and_then(|o| assets_check::run(&o))
        }
        _ => Err(usage()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
