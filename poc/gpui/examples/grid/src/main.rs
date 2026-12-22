fn main() {
    let args = grid::parse_args(std::env::args().skip(1));
    harness::run("grid", move |window, cx| grid::build(args, window, cx));
}
