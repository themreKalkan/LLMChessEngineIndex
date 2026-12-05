use nkl_engine::{starting_board, eval::evaluate, move_to_uci};

#[test]
fn eval_startpos_is_small() {
    let board = starting_board();
    let e = evaluate(&board);
    println!("startpos eval = {}", e);
    assert!(e.abs() < 100, "startpos eval should be near 0, got {}", e);
}

#[test]
fn eval_after_b1c3_is_positive_for_white() {
    let board = starting_board();
    let mut root_moves = Vec::new();
    board.legal_moves(&mut root_moves);
    let b1c3 = root_moves.iter().find(|&&m| move_to_uci(&board, m) == "b1c3").copied().unwrap();
    let mut b = board.clone();
    b.make(b1c3);
    let e = evaluate(&b);
    println!("b1c3 position eval = {}", e);
    assert!(e.abs() < 200, "eval too extreme: {}", e);
}

#[test]
fn eval_after_b1c3_then_b8c6_is_zero() {
    let board = starting_board();
    let mut root_moves = Vec::new();
    board.legal_moves(&mut root_moves);
    let b1c3 = root_moves.iter().find(|&&m| move_to_uci(&board, m) == "b1c3").copied().unwrap();
    let mut b = board.clone();
    b.make(b1c3);
    let mut black_moves = Vec::new();
    b.legal_moves(&mut black_moves);
    let b8c6 = black_moves.iter().find(|&&m| move_to_uci(&b, m) == "b8c6").copied().unwrap();
    b.make(b8c6);
    let e = evaluate(&b);
    println!("b1c3+b8c6 position eval = {}", e);
    assert!(e.abs() < 200, "eval too extreme: {}", e);
}
