// Package v5 builds the forward Flexible Color Look in encoded sRGB.
// It predicts a point transform. Spatial detail is handled by the XMP layer.
package v5

import (
	"embed"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"math"
	"runtime"
	"sync"

	"github.com/justinthevoid/recipe/internal/models"
)

const (
	size  = 32
	hues  = 96 // knots of the slider curves
	turns = 64 // knots of the neutral rendering
)

type vec [3]float64

// Fitted to NX Studio's renders of a synthetic chart. See README.md.
type numbers struct {
	// From inner to display: brightness and strength, in even steps.
	Inner struct {
		Lightest  float64
		Light     [33]float64
		Strongest float64
		Strong    [25]float64
	}
	// The neutral rendering, round the inner hues.
	Base    struct{ Turn, Gain, Light [turns]float64 }
	Lean    [2]float64
	Squares [4]float64
	// Each Color Blender slider lowered and raised: turn, strength and
	// light round the inner hues, in thousandths at 100.
	Blender [48][3][hues]float64
	Grades  struct {
		Edges   [4]float64
		Width   [2]float64
		Balance float64
		Light   [2][17]float64
		Strong  [17]float64
		Hues    [3][36]float64
	}
	Saturation struct {
		Strongest float64
		Strengths [11][17]float64
		Light     [2][2]float64
	}
	Contrast struct {
		Shares [4]float64
		Adds   [33]float64
	}
	Tone struct{ Highlights, Shadows, Whites, Blacks [2][65]float64 }
}

//go:embed numbers.json base.f64
var data embed.FS

// Decode only on first use. Shared values are immutable across calls.
var fitted = sync.OnceValue(func() *numbers {
	n := new(numbers)
	raw, err := data.ReadFile("numbers.json")
	if err == nil {
		err = json.Unmarshal(raw, n)
	}
	if err != nil {
		panic(fmt.Sprintf("embedded v5 numbers: %v", err))
	}
	return n
})

type node struct {
	color vec
	patch Patch
}

var base = sync.OnceValues(func() ([]node, error) {
	raw, err := data.ReadFile("base.f64")
	if err != nil {
		return nil, err
	}
	if len(raw) != 17*17*17*3*8 {
		return nil, fmt.Errorf("invalid v5 base size")
	}
	var grid [17 * 17 * 17]vec
	for i := range grid {
		for j := range grid[i] {
			grid[i][j] = math.Float64frombits(binary.LittleEndian.Uint64(raw))
			raw = raw[8:]
		}
	}
	out := make([]node, size*size*size)
	for i := range out {
		// Both grids use blue as the fastest varying coordinate.
		x := resample(&grid, i/(size*size), i/size%size, i%size)
		out[i] = node{x, Place(x)}
	}
	return out, nil
})

func resample(grid *[17 * 17 * 17]vec, r, g, b int) vec {
	var base int
	var weight [3][2]float64
	for i, x := range [3]int{r, g, b} {
		pos := float64(x) / float64(size-1) * 16
		j := min(int(pos), 15)
		f := pos - float64(j)
		weight[i] = [2]float64{1 - f, f}
		base = base*17 + j
	}
	var sum vec
	for dr, wr := range weight[0] {
		for dg, wg := range weight[1] {
			for db, wb := range weight[2] {
				node := grid[base+dr*17*17+dg*17+db]
				for k := range sum {
					sum[k] += node[k] * (wr * wg * wb)
				}
			}
		}
	}
	// The fitted base can extend outside the cube. Clip after interpolation.
	return sum.clipped()
}

// Table returns a 32³ RGBTable in R-outer, B-inner order. The caller
// supplies samples only when a stored tone curve was positively identified.
func Table(r *models.UniversalRecipe, samples *[257]uint16) ([][3]uint16, error) {
	if r == nil {
		return nil, fmt.Errorf("v5 requires a recipe")
	}
	grid, err := base()
	if err != nil {
		return nil, err
	}
	l, err := Prepare(r, samples)
	if err != nil {
		return nil, err
	}
	out := make([][3]uint16, len(grid))
	fill := func(first, last int) {
		for i := first; i < last; i++ {
			y := grid[i].color
			if l.active {
				y = l.At(&grid[i].patch)
			}
			for k, v := range y {
				// Round to single precision before adding 0.5, as Rust does.
				out[i][k] = uint16(float64(float32(float32(v)*65535)) + .5)
			}
		}
	}
	// Split independent red planes across a small, bounded set of workers.
	workers := min(4, runtime.GOMAXPROCS(0))
	if !l.active || workers == 1 {
		fill(0, len(out))
		return out, nil
	}
	var wg sync.WaitGroup
	for id := range workers {
		wg.Go(func() { fill(id*size/workers*size*size, (id+1)*size/workers*size*size) })
	}
	wg.Wait()
	return out, nil
}
