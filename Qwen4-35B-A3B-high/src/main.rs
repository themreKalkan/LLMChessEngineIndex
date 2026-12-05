fn main() {
    // Pre-initialize the expensive static tables (magic bitboards, Zobrist
    // keys) up front. They are also lazily initialized on first use, so this
    // is only about keeping the first search fast.
    qwen_chess::magic::magics();
    qwen_chess::zobrist::zobrist();

    qwen_chess::uci::run();
}