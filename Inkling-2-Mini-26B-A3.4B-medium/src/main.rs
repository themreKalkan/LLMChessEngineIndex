//! UCI / perft command-line front-end for the classic chess engine.

use nkl_engine::{
    board::{Board, Zobrist},
    search::{move_to_uci, perft, Search, TranspositionTable},
};
use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

const BASE_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 2 && args[1] == "moves" {
        let mut fen = String::new();
        if args.len() >= 3 {
            fen = args[2..].join(" ");
        }
        if fen.is_empty() {
            fen = BASE_FEN.to_string();
        }
        let keys = Arc::new(Zobrist::new());
        let board = Board::from_fen(&fen, &keys).unwrap_or_else(|| panic!("invalid FEN: {}", fen));
        let mut legal = Vec::new();
        board.legal_moves(&mut legal);
        for m in legal.iter() {
            println!("{}", move_to_uci(&board, *m));
        }
        return;
    }

    if args.len() >= 2 && args[1] == "perft" {
        let mut depth: i32 = 1;
        let mut fen: String = String::new();
        if args.len() >= 3 {
            let d = args[2].parse::<i32>().unwrap_or(1);
            depth = d;
            if args.len() >= 4 {
                fen = args[3..].join(" ");
            }
        }
        if fen.is_empty() {
            fen = BASE_FEN.to_string();
        }
        let keys = Arc::new(Zobrist::new());
        let board = Board::from_fen(&fen, &keys).unwrap_or_else(|| panic!("invalid FEN: {}", fen));
        let nodes = perft(&board, depth);
        println!("{}", nodes);
        return;
    }

    // default: UCI loop
    uci_loop();
}

struct Engine {
    keys: Arc<Zobrist>,
    board: Board,
    tt: Arc<Mutex<TranspositionTable>>,
}

impl Engine {
    fn new() -> Self {
        let keys = Arc::new(Zobrist::new());
        let board = Board::from_fen(BASE_FEN, &keys).unwrap();
        Engine {
            keys,
            board,
            tt: Arc::new(Mutex::new(TranspositionTable::new(128))),
        }
    }
}

fn uci_loop() {
    let mut engine = Engine::new();

    // Reader thread: forwards every stdin line to the command channel.
    let (cmd_tx, cmd_rx) = mpsc::channel::<String>();
    {
        std::thread::spawn(move || {
            let stdin = io::stdin();
            let mut reader = stdin.lock();
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(_) => break,
                }
                let line = line.trim().to_string();
                if line.is_empty() {
                    continue;
                }
                if cmd_tx.send(line).is_err() {
                    break;
                }
            }
        });
    }

    let stop = Arc::new(AtomicBool::new(false));

    loop {
        let line = match cmd_rx.recv() {
            Ok(l) => l,
            Err(_) => break,
        };
        let tokens: Vec<&str> = line.split_whitespace().collect();
        match tokens[0] {
            "uci" => {
                println!("id name nkl-engine");
                println!("id author nkl");
                println!("option name Hash type spin default 128 min 1 max 1024");
                println!("option name MultiPV type spin default 1 min 1 max 1");
                println!("uciok");
                let _ = io::stdout().flush();
            }
            "isready" => {
                println!("readyok");
                let _ = io::stdout().flush();
            }
            "ucinewgame" => {
                *engine.tt.lock().unwrap_or_else(|e| e.into_inner()) =
                    TranspositionTable::new(128);
            }
            "setoption" => {
                let mut name = "";
                let mut value = "";
                for i in 1..tokens.len() {
                    if tokens[i] == "name" && i + 1 < tokens.len() {
                        name = tokens[i + 1];
                    } else if tokens[i] == "value" && i + 1 < tokens.len() {
                        value = tokens[i + 1];
                    }
                }
                if name.eq_ignore_ascii_case("hash") {
                    if let Ok(h) = value.parse::<usize>() {
                        *engine.tt.lock().unwrap_or_else(|e| e.into_inner()) =
                            TranspositionTable::new(h);
                    }
                }
            }
            "position" => {
                handle_position(&mut engine, &tokens);
            }
            "go" => {
                stop.store(false, Ordering::Relaxed);
                let (max_depth, budget_ms) = parse_go(&tokens);
                // 0 budget means unbounded (go infinite / bare go): the
                // stop flag ends the search.
                let budget = if budget_ms == 0 {
                    Duration::from_secs(3600)
                } else {
                    Duration::from_millis(budget_ms)
                };
                match run_search(&engine, max_depth, budget, &stop, &cmd_rx) {
                    Some((best_move, _score, _depth, _nodes)) => {
                        let uci_move = move_to_uci(&engine.board, best_move);
                        println!("bestmove {}", uci_move);
                        let _ = io::stdout().flush();
                    }
                    None => {
                        // quit was received during the search
                        break;
                    }
                }
            }
            "stop" => {
                stop.store(true, Ordering::Relaxed);
            }
            "quit" => break,
            _ => {}
        }
    }
}

// The wait-for-search loop runs the search on a dedicated thread while the
// main thread drains queued commands (so stop/quit are handled immediately).
fn run_search(
    engine: &Engine,
    max_depth: i32,
    budget: Duration,
    stop: &Arc<AtomicBool>,
    cmd_rx: &mpsc::Receiver<String>,
) -> Option<(u16, i32, i32, u64)> {
    let (result_tx, result_rx) = mpsc::channel::<(u16, i32, i32, u64)>();
    let board = engine.board.clone();
    let tt = engine.tt.clone();
    let stop_flag = stop.clone();
    let start = Instant::now();
    std::thread::spawn(move || {
        let search_board = board.clone();
        let mut search = Search::new(board, tt, budget);
        search.stop_flag = Some(stop_flag.clone());
        let (best_move, score, depth, nodes) = search.iterative_deepening(
            max_depth,
            |depth, score, nodes, best_mv| {
                let elapsed = start.elapsed().as_millis();
                print_info(depth, score, elapsed, nodes, best_mv, &search_board);
            },
        );
        let _ = result_tx.send((best_move, score, depth, nodes));
    });

    // Wait for the search to finish, handling stop/quit from the queue.
    let mut quit_requested = false;
    loop {
        // Drain pending commands (short timeout).
        loop {
            match cmd_rx.recv_timeout(Duration::from_millis(20)) {
                Ok(line) => {
                    let first = line.split_whitespace().next().unwrap_or("");
                    if first == "stop" {
                        stop.store(true, Ordering::Relaxed);
                    } else if first == "quit" {
                        quit_requested = true;
                        stop.store(true, Ordering::Relaxed);
                    }
                    // Other commands are ignored while a search is running.
                }
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        // Check the result.
        match result_rx.try_recv() {
            Ok(result) => {
                if quit_requested {
                    // quit was pressed during the search
                    return None;
                }
                return Some(result);
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                // Search thread died; bail out.
                return Some((0, 0, 0, 0));
            }
        }
    }
}


fn print_info(depth: i32, score: i32, elapsed_ms: u128, nodes: u64, best_move: u16, board: &Board) {
    let move_str = move_to_uci(board, best_move);
    if score.abs() >= 60000 {
        let plies_to_mate = (65000 - score.abs()).max(1);
        let mate_in = plies_to_mate / 2 + 1;
        let sign = if score < 0 { -1 } else { 1 };
        println!("info depth {} score mate {} time {} nodes {} pv {}", depth, sign * mate_in, elapsed_ms, nodes, move_str);
    } else {
        println!("info depth {} score cp {} time {} nodes {} pv {}", depth, score, elapsed_ms, nodes, move_str);
    }
    let _ = io::stdout().flush();
}


fn handle_position(engine: &mut Engine, tokens: &[&str]) {
    // Split into the source part and the moves part
    let mut moves_start = None;
    for (i, &t) in tokens.iter().enumerate() {
        if t == "moves" {
            moves_start = Some(i + 1);
            break;
        }
    }
    let moves: Vec<&str> = if let Some(ms) = moves_start {
        tokens.get(ms..).unwrap_or(&[]).to_vec()
    } else {
        Vec::new()
    };
    let source = &tokens[..moves_start.unwrap_or(tokens.len())];
    let mut new_board = if source.len() >= 2 && source[1] == "startpos" {
        Board::from_fen(BASE_FEN, &engine.keys).unwrap()
    } else if source.len() >= 2 && source[1] == "fen" {
        // fen <6 fields>
        let mut idx = 2;
        let mut parts = Vec::new();
        while idx < source.len() {
            parts.push(source[idx]);
            idx += 1;
        }
        let fen_str = parts.join(" ");
        match Board::from_fen(&fen_str, &engine.keys) {
            Some(b) => b,
            None => {
                // keep the current board
                return;
            }
        }
    } else {
        return;
    };
    for &mv in moves.iter() {
        if let Some(lm) = find_move(&new_board, mv) {
            let _ = new_board.make(lm);
        }
    }
    engine.board = new_board;
}

/// Find the legal move matching UCI notation like "e2e4" / "e7e8q".
fn find_move(board: &Board, mv: &str) -> Option<u16> {
    let chars: Vec<char> = mv.chars().collect();
    if chars.len() < 4 {
        return None;
    }
    let from_file = chars[0] as i32 - b'a' as i32;
    let from_rank = chars[1] as i32 - b'1' as i32;
    let to_file = chars[2] as i32 - b'a' as i32;
    let to_rank = chars[3] as i32 - b'1' as i32;
    if from_file < 0 || from_file > 7 || to_file < 0 || to_file > 7 || from_rank < 0 || from_rank > 7 || to_rank < 0 || to_rank > 7 {
        return None;
    }
    let from = (from_rank * 8 + from_file) as usize;
    let to = (to_rank * 8 + to_file) as usize;
    let mut legal = Vec::with_capacity(64);
    board.legal_moves(&mut legal);
    let promo_expect = if chars.len() >= 5 {
        match chars[4] {
            'q' => Some(4u8),
            'r' => Some(3u8),
            'b' => Some(2u8),
            'n' => Some(1u8),
            _ => None,
        }
    } else {
        Some(0u8)
    };
    for &lm in legal.iter() {
        if nkl_engine::move_from(lm) == from && nkl_engine::move_to(lm) == to {
            let p = nkl_engine::move_promo(lm);
            if promo_expect == Some(0u8) && p == 0 {
                return Some(lm);
            }
            if let Some(pex) = promo_expect {
                if p == pex {
                    return Some(lm);
                }
            }
        }
    }
    None
}

fn parse_go(tokens: &[&str]) -> (i32, u64) {
    // Returns (max_depth, budget_ms as u64; 0 means unbounded).
    let mut depth: Option<i32> = None;
    let mut movetime_ms: Option<u64> = None;
    let mut wtime_ms: Option<u64> = None;
    let mut btime_ms: Option<u64> = None;
    let mut movestogo: Option<u32> = None;
    let mut i = 1;
    while i < tokens.len() {
        match tokens[i] {
            "depth" => {
                if i + 1 < tokens.len() {
                    depth = tokens[i + 1].parse().ok();
                }
                i += 2;
            }
            "movetime" => {
                if i + 1 < tokens.len() {
                    movetime_ms = tokens[i + 1].parse().ok();
                }
                i += 2;
            }
            "wtime" => {
                if i + 1 < tokens.len() {
                    wtime_ms = tokens[i + 1].parse().ok();
                }
                i += 2;
            }
            "btime" => {
                if i + 1 < tokens.len() {
                    btime_ms = tokens[i + 1].parse().ok();
                }
                i += 2;
            }
            "movestogo" => {
                if i + 1 < tokens.len() {
                    movestogo = tokens[i + 1].parse().ok();
                }
                i += 2;
            }
            "infinite" => {
                // nothing special beyond the default: no time limit
                i += 1;
            }
            _ => i += 1,
        }
    }
    let max_depth = depth.unwrap_or(64);
    // Bounded budgets
    if let Some(mt) = movetime_ms {
        return (max_depth, mt);
    }
    let effective_time = wtime_ms.or(btime_ms);
    if let Some(w) = effective_time {
        let reserve = 60u64;
        let per_move = match movestogo {
            Some(ms) if ms > 0 => (w.saturating_sub(reserve)) / ms as u64,
            _ => w / 40,
        };
        let target = per_move.clamp(30, w.saturating_sub(reserve).max(30));
        return (max_depth, target);
    }
    // Unbounded: 0 returned, interpreted by the caller as "no time limit"
    (max_depth, 0)
}
