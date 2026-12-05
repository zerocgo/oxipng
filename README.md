### oxipng

[![CI](https://github.com/zerocgo/oxipng/actions/workflows/ci.yml/badge.svg)](https://github.com/zerocgo/oxipng/actions/workflows/ci.yml)
[![Go Reference](https://pkg.go.dev/badge/github.com/zerocgo/oxipng.svg)](https://pkg.go.dev/github.com/zerocgo/oxipng)

Zero-`cgo` Go bindings for [`oxipng`](https://github.com/oxipng/oxipng) powered by [`scarf`](https://github.com/ekesti/scarf).

Losslessly optimizes PNG byte streams and encodes `*image.NRGBA` or raw RGBA8 buffers to compact PNGs (with parallel filter evaluation, custom PNG chunk allow/deny lists, optional Zopfli compression, and non-blocking `context.Context`-cancellable async optimization) using `CGO_ENABLED=0` across 64-bit `linux`, `darwin`, and `windows` (`amd64` and `arm64`).

#### Usage

```sh
go get github.com/zerocgo/oxipng
```

```go
// Losslessly optimize PNG bytes with balanced defaults:
optimized, err := oxipng.Optimize(pngBytes, oxipng.DefaultOptions())
if err != nil {
	log.Fatal(err)
}

// Keep only specific 4-byte ASCII PNG chunks (or strip specific ones with StripChunksStrip):
opts := oxipng.DefaultOptions()
opts.Strip = oxipng.StripChunksKeep{Value: []string{"iCCP", "sRGB"}}
opts.UseZopfli = true

// Non-blocking, context-cancellable optimization on a Rust worker thread:
ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
defer cancel()
zopfliPNG, err := oxipng.OptimizeContext(ctx, pngBytes, opts)
if err != nil {
	log.Fatal(err)
}

// Stream with io.Reader / io.Writer or encode *image.NRGBA directly:
if err := oxipng.OptimizeReader(inFile, outFile, oxipng.DefaultOptions()); err != nil {
	log.Fatal(err)
}
if err := oxipng.EncodeNRGBAWriter(outFile, img, oxipng.MaxOptions()); err != nil {
	log.Fatal(err)
}
```

For zero-copy output backed by Rust memory, call `oxipng.OptimizeFromMemory`, `oxipng.OptimizeFromMemoryAsync`, `oxipng.OptimizeRgba`, or `oxipng.OptimizeRgbaAsync` to receive a `*scarf.OwnedBytes` handle.

#### Benchmarks

Measured on Linux `amd64` (Ryzen 7 PRO 8840HS, Go 1.27.3 `CGO_ENABLED=0`, 256x256 structured RGBA image, optimization level 2, release `cdylib` with `lto = "fat"`, reproducible via `just bench`):

| Workload | Time/op | Go Heap Allocs |
| --- | ---: | ---: |
| `OptimizeRgba` 256x256 (level 2) | `4.77 ms` | `120 B` (`4 allocs`) |
| `OptimizeFromMemory` 256x256 PNG (level 2) | `5.29 ms` | `134 B` (`4 allocs`) |
| Go stdlib `image/png.Encode` 256x256 (baseline) | `3.19 ms` | `1.12 MB` (`25 allocs`) |

### License

[MIT](LICENSE). Made by [Ray](https://github.com/so1ve) & [Ekesti Labs](https://github.com/ekesti) with ♥️
