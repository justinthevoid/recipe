package reverse

import (
	"bytes"
	"crypto/sha256"
	"encoding/base32"
	"fmt"
	"math"
	"strings"
	"unicode/utf8"

	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/models"
)

// Keep the camera's G–M scale provisional until confirmed on a Zf.
const enableTint = false
const nxTintPerGM = 3.0

type Settings struct{ Kelvin, Tint, Thirds, ADL int }

type Card struct {
	Name            string `json:"name"`
	WhiteBalance    string `json:"white_balance"`
	Kelvin          int    `json:"kelvin,omitempty"`
	FineTune        string `json:"fine_tune,omitempty"`
	EVThirds        int    `json:"ev_thirds"`
	ActiveDLighting string `json:"active_d_lighting"`
}

func (s Settings) card(name string) (*Card, error) {
	adl := [...]string{"As shot", "Off", "Low", "Normal", "High", "", "Extra high"}
	if s.ADL < 0 || s.ADL >= len(adl) || adl[s.ADL] == "" {
		return nil, fmt.Errorf("invalid Active D-Lighting setting %d", s.ADL)
	}
	if s.Thirds < -9 || s.Thirds > 9 {
		return nil, fmt.Errorf("exposure compensation exceeds the Zf dial")
	}
	c := &Card{Name: name, WhiteBalance: "As shot", EVThirds: s.Thirds, ActiveDLighting: adl[s.ADL]}
	if s.Kelvin == 0 {
		if s.Tint != 0 {
			return nil, fmt.Errorf("tint requires a fixed temperature")
		}
		return c, nil
	}
	if s.Kelvin < 2500 || s.Kelvin > 10000 || s.Tint < -3 || s.Tint > 3 {
		return nil, fmt.Errorf("invalid white balance")
	}
	c.WhiteBalance = "Choose color temperature"
	c.Kelvin = 10 * int(math.RoundToEven(float64(s.Kelvin)/10))
	if enableTint && s.Tint != 0 {
		gm := math.RoundToEven(4*float64(s.Tint)/nxTintPerGM) / 4
		side := "G"
		if gm < 0 {
			side = "M"
		}
		c.FineTune = fmt.Sprintf("%s%.2f", side, math.Abs(gm))
	}
	return c, nil
}

// A 40-bit suffix distinguishes long common prefixes and different edits
// with the same name. Line-ending changes in a checkout do not rename a look.
func shortName(name string, data []byte) string {
	name = strings.Join(strings.Fields(name), " ")
	for len(name) > 10 {
		_, n := utf8.DecodeLastRuneInString(name)
		name = name[:len(name)-n]
	}
	name = strings.TrimSpace(name)
	if name == "" {
		name = "Recipe"
	}
	sum := sha256.Sum256(bytes.ReplaceAll(data, []byte("\r\n"), []byte("\n")))
	return name + "-" + base32.StdEncoding.EncodeToString(sum[:5])
}

var knots = [10]int{0, 18, 38, 63, 92, 125, 161, 196, 228, 255}

func (p Prediction) recipe(src *models.UniversalRecipe, name string) (*models.UniversalRecipe, error) {
	v := p.Controls
	for i, a := range v {
		lo, hi := -100, 100
		switch i {
		case 25, 27, 30:
			lo, hi = 0, 359
		case 26, 28, 31, 35:
			lo = 0
		default:
			if i >= 36 {
				lo, hi = 0, 255
				if i > 36 {
					lo = v[i-1]
				}
			}
		}
		if a < lo || a > hi {
			return nil, fmt.Errorf("invalid predicted control %d (%d outside %d..%d)", i, a, lo, hi)
		}
	}
	return p.renderRecipe(src, name), nil
}

func (p Prediction) renderRecipe(src *models.UniversalRecipe, name string) *models.UniversalRecipe {
	v := p.Controls
	// Fresh controls only. Reapplying calibration, vibrance, split toning
	// or WB from the source would change an already fitted prediction.
	r := &models.UniversalRecipe{
		Name: name, Description: src.Description, Sharpness: src.Sharpness, Clarity: src.Clarity,
		GrainAmount: src.GrainAmount, GrainSize: src.GrainSize,
		Saturation: v[0], XMPCanonicalColorGrading: true,
		ColorGrading: &models.ColorGrading{
			Shadows:    models.ColorGradingZone{Hue: v[25], Chroma: v[26], Brightness: v[32]},
			Highlights: models.ColorGradingZone{Hue: v[27], Chroma: v[28], Brightness: v[34]},
			Midtone:    models.ColorGradingZone{Hue: v[30], Chroma: v[31], Brightness: v[33]},
			Balance:    v[29], Blending: v[35],
		},
	}
	for i, adj := range []*models.ColorAdjustment{&r.Red, &r.Orange, &r.Yellow, &r.Green, &r.Aqua, &r.Blue, &r.Purple, &r.Magenta} {
		*adj = models.ColorAdjustment{Hue: v[1+i], Saturation: v[9+i], Luminance: v[17+i]}
	}
	for i, x := range knots {
		r.PointCurve = append(r.PointCurve, models.ToneCurvePoint{Input: x, Output: v[36+i]})
	}
	return r
}

func Convert(data []byte, model Predictor) ([]byte, *Card, error) {
	if model == nil {
		return nil, nil, fmt.Errorf("engine v3 requires a reverse model")
	}
	f, err := Parse(data)
	if err != nil {
		return nil, nil, err
	}
	p, err := model.Predict(f)
	if err != nil {
		return nil, nil, err
	}
	name := shortName(f.input.Name, data)
	card, err := p.Settings.card(name)
	if err != nil {
		return nil, nil, err
	}
	recipe, err := p.recipe(f.input.UniversalRecipe, name)
	if err != nil {
		return nil, nil, err
	}
	b, err := np3.Generate(recipe)
	if err != nil {
		return nil, nil, err
	}
	return b, card, nil
}
