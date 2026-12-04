package oxipng

import (
	"bytes"
	"encoding/binary"
	"errors"
	"hash/crc32"
	stdimage "image"
	"image/color"
	"image/png"
	"os"
	"path/filepath"
	"testing"

	scarf "github.com/ekesti/scarf/runtime"
)

func testLibPath(t testing.TB) string {
	t.Helper()
	if p := os.Getenv("SCARF_TEST_LIB"); p != "" {
		return p
	}
	return filepath.Join("target", "release", scarf.PlatformLibFilename(DefaultLibName))
}

func initDefaultForTest(t testing.TB) {
	t.Helper()
	SetDefaultOptions(scarf.WithPath(testLibPath(t)))
	if err := Init(); err != nil {
		t.Fatalf("Init: %v", err)
	}
}

// makeTestImage builds a 64x64 NRGBA image with structured patterns and limited
// colors so lossless palette/filter optimization yields clear savings over stdlib png.
func makeTestImage() *stdimage.NRGBA {
	img := stdimage.NewNRGBA(stdimage.Rect(0, 0, 64, 64))
	palette := []color.NRGBA{
		{R: 25, G: 50, B: 120, A: 255},
		{R: 220, G: 80, B: 40, A: 255},
		{R: 40, G: 190, B: 130, A: 255},
		{R: 245, G: 210, B: 60, A: 255},
		{R: 15, G: 20, B: 30, A: 255},
		{R: 250, G: 250, B: 255, A: 255},
		{R: 120, G: 60, B: 200, A: 180},
		{R: 0, G: 0, B: 0, A: 0},
	}
	for y := range 64 {
		for x := range 64 {
			idx := ((x / 4) + (y / 4) + (x^y)%3) % len(palette)
			img.SetNRGBA(x, y, palette[idx])
		}
	}
	return img
}

func assertImagesEqualRGBA(t *testing.T, want, got stdimage.Image) {
	t.Helper()
	wb, gb := want.Bounds(), got.Bounds()
	if wb.Dx() != gb.Dx() || wb.Dy() != gb.Dy() {
		t.Fatalf("bounds mismatch: got %v, want %v", gb, wb)
	}
	for y := range wb.Dy() {
		for x := range wb.Dx() {
			wr, wg, wbv, wa := want.At(wb.Min.X+x, wb.Min.Y+y).RGBA()
			gr, gg, gbv, ga := got.At(gb.Min.X+x, gb.Min.Y+y).RGBA()
			if wr != gr || wg != gg || wbv != gbv || wa != ga {
				t.Fatalf("pixel (%d,%d) mismatch: got (%d,%d,%d,%d), want (%d,%d,%d,%d)",
					x, y, gr, gg, gbv, ga, wr, wg, wbv, wa)
			}
		}
	}
}

// injectTextChunk inserts a valid ancillary tEXt chunk immediately before IEND.
func injectTextChunk(t *testing.T, pngBytes []byte, keyword, text string) []byte {
	t.Helper()
	const iendLen = 12 // 4 length + 4 "IEND" + 4 CRC
	if len(pngBytes) < 8+iendLen {
		t.Fatalf("png too short: %d", len(pngBytes))
	}
	payload := append(append([]byte(keyword), 0), []byte(text)...)
	var chunk bytes.Buffer
	_ = binary.Write(&chunk, binary.BigEndian, uint32(len(payload)))
	chunk.WriteString("tEXt")
	chunk.Write(payload)
	crc := crc32.ChecksumIEEE(chunk.Bytes()[4:])
	_ = binary.Write(&chunk, binary.BigEndian, crc)

	split := len(pngBytes) - iendLen
	out := make([]byte, 0, len(pngBytes)+chunk.Len())
	out = append(out, pngBytes[:split]...)
	out = append(out, chunk.Bytes()...)
	out = append(out, pngBytes[split:]...)
	return out
}

func TestOptimizeStdlibPNG(t *testing.T) {
	initDefaultForTest(t)

	src := makeTestImage()
	var stdBuf bytes.Buffer
	if err := png.Encode(&stdBuf, src); err != nil {
		t.Fatalf("png.Encode: %v", err)
	}
	orig := stdBuf.Bytes()

	opt, err := Optimize(orig, DefaultOptions())
	if err != nil {
		t.Fatalf("Optimize: %v", err)
	}
	if len(opt) >= len(orig) {
		t.Fatalf("expected optimized PNG (%d bytes) to be smaller than stdlib png.Encode (%d bytes)",
			len(opt), len(orig))
	}

	decoded, err := png.Decode(bytes.NewReader(opt))
	if err != nil {
		t.Fatalf("png.Decode optimized: %v", err)
	}
	assertImagesEqualRGBA(t, src, decoded)

	// Also verify zero-copy OptimizeFromMemory returns identical bytes.
	ob, err := OptimizeFromMemory(orig, DefaultOptions())
	if err != nil {
		t.Fatalf("OptimizeFromMemory: %v", err)
	}
	defer ob.Close()
	if !bytes.Equal(ob.Bytes(), opt) {
		t.Fatalf("OptimizeFromMemory output differed from Optimize")
	}
}

func TestEncodeNRGBAAndSubImage(t *testing.T) {
	initDefaultForTest(t)

	src := makeTestImage()
	encoded, err := EncodeNRGBA(src, MaxOptions())
	if err != nil {
		t.Fatalf("EncodeNRGBA: %v", err)
	}

	decoded, err := png.Decode(bytes.NewReader(encoded))
	if err != nil {
		t.Fatalf("png.Decode: %v", err)
	}
	assertImagesEqualRGBA(t, src, decoded)

	// Sub-image with non-tight stride exercises the row-packing path.
	sub := src.SubImage(stdimage.Rect(8, 12, 40, 44)).(*stdimage.NRGBA)
	subPNG, err := EncodeNRGBA(sub, DefaultOptions())
	if err != nil {
		t.Fatalf("EncodeNRGBA subimage: %v", err)
	}
	decodedSub, err := png.Decode(bytes.NewReader(subPNG))
	if err != nil {
		t.Fatalf("png.Decode subimage: %v", err)
	}
	assertImagesEqualRGBA(t, sub, decodedSub)
}

func TestStripChunksAndZopfliAndInterlace(t *testing.T) {
	initDefaultForTest(t)

	src := makeTestImage()
	var buf bytes.Buffer
	if err := png.Encode(&buf, src); err != nil {
		t.Fatalf("png.Encode: %v", err)
	}
	withText := injectTextChunk(t, buf.Bytes(), "Comment", "zerocgo-oxipng-metadata-payload-to-strip")

	keepOpts := DefaultOptions()
	keepOpts.Strip = StripChunksNone{}
	kept, err := Optimize(withText, keepOpts)
	if err != nil {
		t.Fatalf("Optimize keep chunks: %v", err)
	}
	if !bytes.Contains(kept, []byte("tEXt")) {
		t.Fatalf("expected tEXt chunk to be preserved with StripChunksNone")
	}

	stripOpts := DefaultOptions()
	stripOpts.Strip = StripChunksAll{}
	stripped, err := Optimize(withText, stripOpts)
	if err != nil {
		t.Fatalf("Optimize strip all: %v", err)
	}
	if bytes.Contains(stripped, []byte("tEXt")) {
		t.Fatalf("expected tEXt chunk to be removed with StripChunksAll")
	}
	if len(stripped) >= len(kept) {
		t.Fatalf("expected stripped PNG (%d) to be smaller than kept PNG (%d)", len(stripped), len(kept))
	}

	// Verify Zopfli and Adam7 interlacing options work end-to-end.
	interlace := true
	zOpts := DefaultOptions()
	zOpts.UseZopfli = true
	zOpts.Interlace = &interlace
	zPNG, err := Optimize(stripped, zOpts)
	if err != nil {
		t.Fatalf("Optimize zopfli+interlace: %v", err)
	}
	if len(zPNG) <= 28 || zPNG[28] != 1 {
		t.Fatalf("expected Adam7 interlace byte 1, got %d", zPNG[28])
	}
	decoded, err := png.Decode(bytes.NewReader(zPNG))
	if err != nil {
		t.Fatalf("png.Decode zopfli+interlace: %v", err)
	}
	assertImagesEqualRGBA(t, src, decoded)

	// Verify Interlace=&false removes Adam7 interlacing.
	noInterlace := false
	unlaceOpts := DefaultOptions()
	unlaceOpts.Interlace = &noInterlace
	unlaced, err := Optimize(zPNG, unlaceOpts)
	if err != nil {
		t.Fatalf("Optimize remove interlace: %v", err)
	}
	if len(unlaced) <= 28 || unlaced[28] != 0 {
		t.Fatalf("expected non-interlaced byte 0, got %d", unlaced[28])
	}
	decodedUnlaced, err := png.Decode(bytes.NewReader(unlaced))
	if err != nil {
		t.Fatalf("png.Decode unlaced: %v", err)
	}
	assertImagesEqualRGBA(t, src, decodedUnlaced)
}

func TestErrors(t *testing.T) {
	initDefaultForTest(t)

	// Invalid PNG returns OxipngErrorOptimize.
	_, err := Optimize([]byte("not a valid png"), DefaultOptions())
	var optErr OxipngErrorOptimize
	if !errors.As(err, &optErr) {
		t.Fatalf("expected OxipngErrorOptimize, got %T (%v)", err, err)
	}

	// Invalid level returns OxipngErrorInvalidLevel.
	badLevel := DefaultOptions()
	badLevel.Level = 99
	_, err = Optimize([]byte{0x89, 'P', 'N', 'G'}, badLevel)
	var lvlErr OxipngErrorInvalidLevel
	if !errors.As(err, &lvlErr) || lvlErr.Value != 99 {
		t.Fatalf("expected OxipngErrorInvalidLevel{99}, got %T (%v)", err, err)
	}

	// Invalid dimensions return OxipngErrorInvalidDimensions.
	_, err = OptimizeRgba(0, 16, nil, DefaultOptions())
	var dimErr OxipngErrorInvalidDimensions
	if !errors.As(err, &dimErr) || dimErr.Width != 0 || dimErr.Height != 16 {
		t.Fatalf("expected OxipngErrorInvalidDimensions{0, 16}, got %T (%v)", err, err)
	}

	_, err = EncodeNRGBA(nil, DefaultOptions())
	if !errors.As(err, &dimErr) {
		t.Fatalf("expected OxipngErrorInvalidDimensions for nil image, got %T (%v)", err, err)
	}

	// Short RGBA buffer returns OxipngErrorBufferTooSmall.
	_, err = OptimizeRgba(8, 8, make([]byte, 16), DefaultOptions())
	var bufErr OxipngErrorBufferTooSmall
	if !errors.As(err, &bufErr) || bufErr.Need != 256 || bufErr.Got != 16 {
		t.Fatalf("expected OxipngErrorBufferTooSmall{256, 16}, got %T (%v)", err, err)
	}
}
