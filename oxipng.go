package oxipng

import (
	"bytes"
	"context"
	stdimage "image"
	"io"
)

// DefaultOptions returns balanced lossless PNG optimization options
// (preset level 2, safe metadata stripping, and all lossless reductions enabled).
func DefaultOptions() Options {
	return Options{
		Level:              2,
		Strip:              StripChunksSafe{},
		BitDepthReduction:  true,
		ColorTypeReduction: true,
		PaletteReduction:   true,
		GrayscaleReduction: true,
	}
}

// MaxOptions returns aggressive PNG optimization options
// (preset level 6, all ancillary chunks stripped, transparent pixels optimized,
// and all lossless reductions enabled).
func MaxOptions() Options {
	opts := DefaultOptions()
	opts.Level = 6
	opts.Strip = StripChunksAll{}
	opts.OptimizeAlpha = true
	return opts
}

func normalizeOptions(opts Options) Options {
	if opts.Strip == nil {
		opts.Strip = StripChunksNone{}
	}
	return opts
}

func extractNRGBA(img *stdimage.NRGBA) (uint32, uint32, []byte, error) {
	if img == nil {
		return 0, 0, nil, OxipngErrorInvalidDimensions{Width: 0, Height: 0}
	}
	bounds := img.Bounds()
	w, h := bounds.Dx(), bounds.Dy()
	if w <= 0 || h <= 0 {
		return 0, 0, nil, OxipngErrorInvalidDimensions{Width: 0, Height: 0}
	}

	rowBytes := w * 4
	if img.Stride == rowBytes && len(img.Pix) >= h*rowBytes {
		return uint32(w), uint32(h), img.Pix[:h*rowBytes], nil
	}

	rgba := make([]byte, h*rowBytes)
	for y := range h {
		srcOff := y * img.Stride
		dstOff := y * rowBytes
		copy(rgba[dstOff:dstOff+rowBytes], img.Pix[srcOff:srcOff+rowBytes])
	}
	return uint32(w), uint32(h), rgba, nil
}

// Optimize losslessly optimizes a PNG byte slice and returns a Go-owned copy.
func Optimize(pngData []byte, opts Options) ([]byte, error) {
	ob, err := OptimizeFromMemory(pngData, normalizeOptions(opts))
	if err != nil {
		return nil, err
	}
	defer ob.Close()
	return bytes.Clone(ob.Bytes()), nil
}

// OptimizeContext asynchronously optimizes a PNG byte slice on a background
// Rust worker thread and returns a Go-owned copy, honoring ctx cancellation.
func OptimizeContext(ctx context.Context, pngData []byte, opts Options) ([]byte, error) {
	ob, err := OptimizeFromMemoryAsync(ctx, pngData, normalizeOptions(opts))
	if err != nil {
		return nil, err
	}
	defer ob.Close()
	return bytes.Clone(ob.Bytes()), nil
}

// OptimizeReader reads a PNG from r, losslessly optimizes it, and writes the
// resulting PNG to w.
func OptimizeReader(r io.Reader, w io.Writer, opts Options) error {
	pngData, err := io.ReadAll(r)
	if err != nil {
		return err
	}
	ob, err := OptimizeFromMemory(pngData, normalizeOptions(opts))
	if err != nil {
		return err
	}
	defer ob.Close()
	_, err = w.Write(ob.Bytes())
	return err
}

// EncodeNRGBA encodes an *image.NRGBA directly into an optimized PNG byte slice.
func EncodeNRGBA(img *stdimage.NRGBA, opts Options) ([]byte, error) {
	width, height, rgba, err := extractNRGBA(img)
	if err != nil {
		return nil, err
	}
	ob, err := OptimizeRgba(width, height, rgba, normalizeOptions(opts))
	if err != nil {
		return nil, err
	}
	defer ob.Close()
	return bytes.Clone(ob.Bytes()), nil
}

// EncodeNRGBAWriter encodes an *image.NRGBA directly into an optimized PNG and
// writes it to w.
func EncodeNRGBAWriter(w io.Writer, img *stdimage.NRGBA, opts Options) error {
	width, height, rgba, err := extractNRGBA(img)
	if err != nil {
		return err
	}
	ob, err := OptimizeRgba(width, height, rgba, normalizeOptions(opts))
	if err != nil {
		return err
	}
	defer ob.Close()
	_, err = w.Write(ob.Bytes())
	return err
}
