### oxipng

[![CI](https://github.com/zerocgo/oxipng/actions/workflows/ci.yml/badge.svg)](https://github.com/zerocgo/oxipng/actions/workflows/ci.yml)
[![Go Reference](https://pkg.go.dev/badge/github.com/zerocgo/oxipng.svg)](https://pkg.go.dev/github.com/zerocgo/oxipng)

Zero-`cgo` Go bindings for [`oxipng`](https://github.com/oxipng/oxipng) powered by [`scarf`](https://github.com/ekesti/scarf).

Losslessly optimizes PNG byte streams and encodes `*image.NRGBA` or raw RGBA8 buffers to compact PNGs (with parallel filter evaluation and optional Zopfli compression) using `CGO_ENABLED=0` across 64-bit `linux`, `darwin`, and `windows` (`amd64` and `arm64`).

#### Usage

```sh
go get github.com/zerocgo/oxipng
```

```go
optimized, err := oxipng.Optimize(pngBytes, oxipng.DefaultOptions())
if err != nil {
	log.Fatal(err)
}

// Or encode a Go *image.NRGBA directly to a maximally optimized PNG:
encoded, err := oxipng.EncodeNRGBA(img, oxipng.MaxOptions())
if err != nil {
	log.Fatal(err)
}
```

For zero-copy output backed by Rust memory, call `oxipng.OptimizeFromMemory(pngBytes, opts)` or `oxipng.OptimizeRgba(width, height, rgba, opts)` to receive a `*runtime.OwnedBytes` handle.

### License

[MIT](LICENSE). Made by [Ray](https://github.com/so1ve) & [Ekesti Labs](https://github.com/ekesti) with ♥️
