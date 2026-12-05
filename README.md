# LLMChessEngineIndex

Chess engines written by fully local LLMs and open-weight models.

## Which Models?

Only models that fit in 24 GB of VRAM are included, each run at the reasoning-effort level that gives the best performance.

### Model List

1. Qwen 3.8 27B
2. Inkling 2 Mini 26B A3.4B
3. Qwen 4 35B A3B
4. MiniCPM5 15B A2.5B
5. Ornith 1.5 35B A3B

(This is just the beginning. New models and older popular options will be added.)

### Prompt

> Hello, [Model Name]. Here is what I would like you to do: build a chess engine from scratch. It should use a "classic" evaluation function. Beyond that, make it as strong as you possibly can. You must use the Rust programming language throughout the entire project. You are not permitted to look at the source code of other chess engines. You are also not allowed to run or test the engine in a live environment; you may only compile the code and test the search logic. Techniques such as SPRT (Sequential Probability Ratio Test) or SPSA (Simultaneous Perturbation Stochastic Approximation) are prohibited. Let's get started!

### Why Rust?

I have been a chess engine developer for a long time, and I write my engines in Rust. Rust is the language I am most comfortable with and understand best, which is why I chose it. Many modern chess engines, including some very strong ones, are also written in Rust.
