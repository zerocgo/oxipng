package oxipng

import (
	"bytes"
	stdimage "image"
	"image/color"
	"image/png"
	"testing"
)

func makeBenchPNGImage(w, h int) *stdimage.NRGBA {
	img := stdimage.NewNRGBA(stdimage.Rect(0, 0, w, h))
	palette := []color.NRGBA{
		{R: 25, G: 50, B: 120, A: 255},
		{R: 220, G: 80, B: 40, A: 255},
		{R: 40, G: 190, B: 130, A: 255},
		{R: 245, G: 210, B: 60, A: 255},
		{R: 15, G: 20, B: 30, A: 255},
		{R: 250, G: 250, B: 255, A: 255},
		{R: 120, G: 60, B: 200, A: 220},
		{R: 0, G: 0, B: 0, A: 0},
	}
	for y := range h {
		for x := range w {
			idx := ((x / 8) + (y / 8) + (x^y)%3) % len(palette)
			img.SetNRGBA(x, y, palette[idx])
		}
	}
	return img
}

func BenchmarkOptimizeFromMemory256Preset2(b *testing.B) {
	initTestLib(b)
	img := makeBenchPNGImage(256, 256)
	var buf bytes.Buffer
	if err := png.Encode(&buf, img); err != nil {
		b.Fatalf("png.Encode: %v", err)
	}
	rawPNG := buf.Bytes()
	opts := DefaultOptions()
	opts.Level = 2

	b.SetBytes(int64(len(rawPNG)))
	b.ResetTimer()
	for b.Loop() {
		ob, err := OptimizeFromMemory(rawPNG, opts)
		if err != nil {
			b.Fatalf("OptimizeFromMemory: %v", err)
		}
		ob.Close()
	}
}

func BenchmarkOptimizeRgba256Preset2(b *testing.B) {
	initTestLib(b)
	img := makeBenchPNGImage(256, 256)
	opts := DefaultOptions()
	opts.Level = 2

	b.SetBytes(int64(len(img.Pix)))
	b.ResetTimer()
	for b.Loop() {
		ob, err := OptimizeRgba(256, 256, img.Pix, opts)
		if err != nil {
			b.Fatalf("OptimizeRgba: %v", err)
		}
		ob.Close()
	}
}

func BenchmarkStdlibPNGEncode256(b *testing.B) {
	img := makeBenchPNGImage(256, 256)
	var buf bytes.Buffer
	b.SetBytes(int64(len(img.Pix)))
	b.ResetTimer()
	for b.Loop() {
		buf.Reset()
		if err := png.Encode(&buf, img); err != nil {
			b.Fatalf("png.Encode: %v", err)
		}
	}
}
