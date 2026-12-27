// Command fuzz gives the same damaged and odd presets to the Go and Rust
// converters and reports every difference, panic, hang and slow case.
//
// Build the Rust side first, then run from the repository root:
//
//	cargo build --release --locked --manifest-path crates/Cargo.toml -p recipe-core --example fuzz_worker
//	go run ./crates/parity/fuzz -rust crates/target/release/examples/fuzz_worker
//
// Every case follows from the seed, its kind and its number, so a finding can be
// replayed with -kind, -first and -cases 1. -out keeps the reduced inputs.
package main

import (
	"bufio"
	"bytes"
	"encoding/binary"
	"flag"
	"fmt"
	"io"
	"io/fs"
	"log/slog"
	"math/rand/v2"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"
)

type test struct {
	operation byte
	input     []byte
}

type result struct {
	status byte // 0 output, 1 error text, 2 panic, 3 no answer
	micros uint32
	bytes  []byte
}

// worker is one long-running Rust process.
type worker struct {
	path string
	cmd  *exec.Cmd
	in   io.WriteCloser
	out  *bufio.Reader
}

func (w *worker) start() {
	w.cmd = exec.Command(w.path)
	w.in, _ = w.cmd.StdinPipe()
	out, _ := w.cmd.StdoutPipe()
	w.out = bufio.NewReaderSize(out, 1<<16)
	if err := w.cmd.Start(); err != nil {
		panic(err)
	}
}

func (w *worker) stop() {
	w.in.Close()
	w.cmd.Process.Kill()
	w.cmd.Wait()
}

const patience = 60 * time.Second

func (w *worker) read() (result, bool) {
	timer := time.AfterFunc(patience, func() { w.cmd.Process.Kill() })
	defer timer.Stop()
	var header [9]byte
	if _, err := io.ReadFull(w.out, header[:]); err != nil {
		return result{status: 3}, false
	}
	r := result{header[0], binary.LittleEndian.Uint32(header[1:]), make([]byte, binary.LittleEndian.Uint32(header[5:]))}
	_, err := io.ReadFull(w.out, r.bytes)
	return r, err == nil
}

func (w *worker) answers(tests []test) []result {
	results := make([]result, 0, len(tests))
	for len(results) < len(tests) {
		rest := tests[len(results):]
		in, done := w.in, make(chan struct{})
		go func() {
			defer close(done)
			buffered := bufio.NewWriterSize(in, 1<<16)
			for _, t := range rest {
				header := binary.LittleEndian.AppendUint32([]byte{t.operation}, uint32(len(t.input)))
				buffered.Write(header)
				buffered.Write(t.input)
			}
			buffered.Flush()
		}()
		ok := true
		for range rest {
			var r result
			r, ok = w.read()
			results = append(results, r)
			if !ok {
				w.stop()
				w.start()
				break
			}
		}
		<-done
	}
	return results
}

func goAnswer(t test) (r result) {
	start := time.Now()
	defer func() {
		if e := recover(); e != nil {
			r = result{status: 2, bytes: fmt.Append(nil, e)}
		}
		r.micros = uint32(time.Since(start).Microseconds())
	}()
	out, err := answer(t.operation, slices.Clone(t.input))
	if err != nil {
		return result{status: 1, bytes: []byte(err.Error())}
	}
	return result{bytes: out}
}

var (
	quoted     = regexp.MustCompile(`(?s)"(?:[^"\\]|\\.)*"|'.*'`)
	digits     = regexp.MustCompile(`-?(?:0x[0-9a-f]+|[0-9]+)`)
	parameters = regexp.MustCompile(`\b[A-Z][A-Za-z]+[0-9]*\b`)
	statuses   = []string{"output", "error", "panic", "no answer"}
)

func shape(text []byte) string {
	s := quoted.ReplaceAllString(string(text), `""`)
	s = digits.ReplaceAllString(parameters.ReplaceAllString(s, "NAME"), "#")
	return strings.ToValidUTF8(s[:min(len(s), 200)], "?")
}

var namedSetting = regexp.MustCompile(`(?:parse|validate) xmp \(([\w:]+)\)(?:: invalid value ("(?:[^"\\]|\\.)*"))?`)
var lineBreakEntity = regexp.MustCompile(`&#x[9AD];|\\[nrt]`)
var emptyPrefix = regexp.MustCompile(`[\s<]:\w`)
var xmlSyntaxError = regexp.MustCompile(`\(xml unmarshal\)| at \d+:\d+|with DTD detected|root node|invalid utf-8 sequence|incomplete utf-8`)

// badSetting is the setting an error complains about, with its value.
func badSetting(text []byte) string {
	match := namedSetting.FindSubmatch(text)
	if match == nil {
		return ""
	}
	value, _ := strconv.Unquote(string(match[2]))
	return string(match[1]) + " " + strings.NewReplacer("\n", " ", "\r", " ", "\t", " ").Replace(value)
}

func sharedPrefix(a, b []byte) int {
	i := 0
	for i < min(len(a), len(b)) && a[i] == b[i] {
		i++
	}
	return i
}

// compare returns "" or the kind of difference.
func compare(operation byte, input []byte, want, got result) string {
	// An absurd exposure gives a cube of NaN and infinity on both sides.
	if operation == jsonToLUT && want.status == 0 && got.status == 0 && bytes.Contains(want.bytes, []byte("\x00\x00\xc0\x7f")) {
		return ""
	}
	if want.status == got.status && bytes.Equal(want.bytes, got.bytes) && want.status < 2 {
		return ""
	}
	// XML makes line breaks and tabs in an attribute spaces. Go does not.
	if want.status+got.status == 0 && bytes.Equal(lineBreakEntity.ReplaceAll(want.bytes, []byte(" ")), got.bytes) {
		return ""
	}
	// Adding a camera profile to a color near the largest number wraps around in Go.
	if bytes.Contains(input, []byte(":9223372036854775807")) || bytes.Contains(input, []byte(":-9223372036854775808")) {
		if want.status+got.status == 0 {
			return ""
		}
	}
	// Go takes a name that starts with a colon as one without a prefix.
	if want.status < 2 && got.status == 1 && emptyPrefix.Match(input) {
		return ""
	}
	// Each side checks its own export of authored points in another order.
	if operation == np3NativePoints && want.status == 1 && got.status == 1 && bytes.Contains(want.bytes, []byte("did not preserve every authored")) {
		return ""
	}
	// Go's sort keeps points at the same input in no particular order after 12.
	if operation == xmpFlatten && want.status+got.status == 0 && bytes.Count(input, []byte("li>")) > 24 {
		return ""
	}
	if want.status == 0 && got.status == 0 {
		i := sharedPrefix(want.bytes, got.bytes)
		before := want.bytes[max(0, i-60):i]
		if operation == np3ToNP3 || operation == np3Edit || operation == jsonToNP3 || operation == xmpToNP3 || operation == xmpFlatten {
			return fmt.Sprintf("bytes at %#x", i)
		}
		return "bytes after " + shape(before)
	}
	// The two XML libraries disagree about broken files, and explain them in their own words.
	if xmlSyntaxError.Match(want.bytes) || xmlSyntaxError.Match(got.bytes) {
		return ""
	}
	if want.status == 1 && got.status == 1 {
		// Of several bad settings, or names for one, each side may meet another first.
		a, b := badSetting(want.bytes), badSetting(got.bytes)
		if a != "" && b != "" && a != b {
			return ""
		}
		// XML makes line breaks and tabs in an attribute spaces. Go does not.
		// A number just too large with a stray character after it has two faults.
		same := strings.NewReplacer("\\n", " ", "\\r", " ", "\\t", " ", "value out of range", "invalid syntax")
		if same.Replace(string(want.bytes)) == same.Replace(string(got.bytes)) {
			return ""
		}
	}
	// Nobody sees the reason for a refused edit: only a library caller can ask for one.
	if want.status == 1 && got.status == 1 && operation == np3Edit {
		return ""
	}
	side := func(r result) string {
		if r.status == 0 || r.status == 3 {
			return statuses[r.status]
		}
		return statuses[r.status] + " " + shape(r.bytes)
	}
	return "Go: " + side(want) + " | Rust: " + side(got)
}

type kind struct {
	name       string
	operations []byte
	input      func(r *rand.Rand, number int) []byte
}

func seedFiles(suffix string) (files [][]byte) {
	for _, dir := range []string{"cmd", "internal", "web/public", "web/src", "web/static"} {
		filepath.WalkDir(filepath.Join(root, dir), func(path string, entry fs.DirEntry, err error) error {
			if err == nil && strings.EqualFold(filepath.Ext(path), suffix) {
				if data, err := os.ReadFile(path); err == nil {
					files = append(files, data)
				}
			}
			return nil
		})
	}
	return files
}

func kinds() []kind {
	np3s, xmps := seedFiles(".np3"), seedFiles(".xmp")
	mutatedNP3 := func(r *rand.Rand, _ int) []byte { return mutateNP3(r, np3s) }
	mutatedXMP := func(r *rand.Rand, _ int) []byte { return mutateXMP(r, xmps) }
	json := func(r *rand.Rand, _ int) []byte { return edited(r, np3s, xmps) }
	// Engine v5 takes few files, so stay close to those.
	var v5Files [][]byte
	for _, file := range np3s {
		if _, err := answer(np3V5, file); err == nil {
			v5Files = append(v5Files, file)
		}
	}
	nearV5 := func(r *rand.Rand, _ int) []byte {
		if r.IntN(4) == 0 {
			return mutateNP3(r, np3s)
		}
		data := slices.Clone(pick(r, v5Files))
		for range 1 + r.IntN(4) {
			data[60+r.IntN(len(data)-60)] = edgeByte(r)
		}
		return data
	}
	canonical := func(r *rand.Rand, _ int) []byte {
		data := mutateXMP(r, xmps)
		var attributes strings.Builder
		for _, name := range []string{"HighlightHue", "HighlightSaturation", "ShadowHue", "ShadowSaturation"} {
			if !bytes.Contains(data, []byte("SplitToning"+name)) {
				fmt.Fprintf(&attributes, ` crs:SplitToning%s="%d"`, name, r.IntN(101))
			}
		}
		return bytes.Replace(data, []byte("Description "), []byte("Description"+attributes.String()+" "), 1)
	}
	// Every length of every file, cut short or padded with zeros.
	lengths := func(_ *rand.Rand, number int) []byte {
		number = number * 7919 % (len(np3s) * 1500) // Spread out, and all of them after that many cases.
		file, n := np3s[number%len(np3s)], number/len(np3s)
		return append(slices.Clone(file[:min(n, len(file))]), make([]byte, max(0, n-len(file)))...)
	}
	modeOperations := make([]byte, len(modes))
	for i := range modes {
		modeOperations[i] = firstMode + byte(i)
	}
	return []kind{
		{"np3", []byte{np3ToXMP, np3Inspect, np3Model, np3ToNP3, np3Flatten, np3Densify, np3Raw, np3Chain, np3Optics, np3NativePoints, detect}, mutatedNP3},
		{"np3-lengths", []byte{np3Model, np3ToXMP, np3Inspect, np3ToNP3}, lengths},
		{"np3-modes", modeOperations, mutatedNP3},
		{"np3-v5", []byte{np3V5}, nearV5},
		{"np3-edits", []byte{np3Edit}, func(r *rand.Rand, _ int) []byte { return edit(r, np3s) }},
		{"xmp", []byte{xmpToNP3, xmpInspect, xmpModel, xmpFlatten, xmpToXMP, xmpChain, xmpCanonical, detect}, mutatedXMP},
		{"xmp-plain", []byte{xmpToNP3, xmpModel, xmpFlatten, xmpToXMP, xmpChain}, func(r *rand.Rand, _ int) []byte { return plainXMP(r, false) }},
		{"xmp-v5", []byte{xmpCanonicalV5, xmpCanonical}, canonical},
		{"xmp-card", []byte{xmpCard}, func(r *rand.Rand, _ int) []byte { return plainXMP(r, r.IntN(8) > 0) }},
		{"json", []byte{jsonToNP3}, json},
		{"json-v5", []byte{jsonToV5}, json},
		{"json-lut", []byte{jsonToLUT}, json},
	}
}

type finding struct {
	count  int
	number int
	test   test
	want   result
	got    result
}

type report struct {
	sync.Mutex
	findings map[string]*finding
	cases    atomic.Int64
	outputs  atomic.Int64
	refused  atomic.Int64 // Broken XML that only Rust refuses.
	slowest  [2]uint32
	slow     [2]test
}

func (all *report) add(kind string, number int, t test, want, got result) {
	all.cases.Add(1)
	if want.status == 0 {
		all.outputs.Add(1)
	}
	difference := compare(t.operation, t.input, want, got)
	all.Lock()
	defer all.Unlock()
	for i, micros := range []uint32{want.micros, got.micros} {
		if micros > all.slowest[i] {
			all.slowest[i], all.slow[i] = micros, t
		}
	}
	if difference == "" {
		if want.status == 0 && got.status == 1 {
			all.refused.Add(1)
		}
		return
	}
	key := fmt.Sprintf("%s operation %d: %s", kind, t.operation, difference)
	if known := all.findings[key]; known != nil {
		if known.count++; len(t.input) >= len(known.test.input) {
			return
		}
		known.number, known.test, known.want, known.got = number, t, want, got
		return
	}
	all.findings[key] = &finding{1, number, t, want, got}
}

// reduce removes stretches of the input for as long as the difference stays.
func reduce(w *worker, f *finding) {
	difference := compare(f.test.operation, f.test.input, f.want, f.got)
	keeps := func(input []byte) bool {
		t := test{f.test.operation, input}
		want, got := goAnswer(t), w.answers([]test{t})[0]
		if compare(t.operation, t.input, want, got) != difference {
			return false
		}
		f.test, f.want, f.got = t, want, got
		return true
	}
	deadline := time.Now().Add(20 * time.Second)
	for size := len(f.test.input) / 2; size > 0 && time.Now().Before(deadline); {
		removed := false
		for at := 0; at+size <= len(f.test.input) && time.Now().Before(deadline); {
			if keeps(slices.Delete(slices.Clone(f.test.input), at, at+size)) {
				removed = true
			} else {
				at += size
			}
		}
		if !removed || size > 1 {
			size /= 2
		}
	}
}

func main() {
	seed := flag.Uint64("seed", 1, "seed of every case")
	first := flag.Int("first", 0, "number of the first case")
	cases := flag.Int("cases", 1000, "inputs for each kind")
	only := flag.String("kind", "", "comma-separated kinds, or all")
	threads := flag.Int("threads", 2, "Go threads, each with a Rust process")
	rust := flag.String("rust", "", "path of the built fuzz_worker example")
	out := flag.String("out", "", "folder for reduced inputs")
	flag.StringVar(&root, "root", ".", "repository root")
	flag.Parse()
	slog.SetDefault(slog.New(slog.DiscardHandler)) // Go logs every wrong checksum.

	failed := false
	for _, k := range kinds() {
		if *only != "" && !slices.Contains(strings.Split(*only, ","), k.name) {
			continue
		}
		if *only == "" && k.name == "xmp-card" {
			continue // Seconds for each case.
		}
		all := &report{findings: map[string]*finding{}}
		start := time.Now()
		var next atomic.Int64
		next.Store(int64(*first))
		const batch = 32
		var group sync.WaitGroup
		for range *threads {
			group.Go(func() {
				w := &worker{path: *rust}
				w.start()
				defer w.stop()
				for {
					from := int(next.Add(batch)) - batch
					if from >= *first+*cases {
						return
					}
					var tests []test
					var numbers []int
					for number := from; number < min(from+batch, *first+*cases); number++ {
						r := rand.New(rand.NewPCG(*seed, uint64(number)))
						input := k.input(r, number)
						// The main operation always, and two of the others.
						operations := []byte{k.operations[0]}
						for range min(2, len(k.operations)-1) {
							operations = append(operations, pick(r, k.operations[1:]))
						}
						for _, operation := range operations {
							tests = append(tests, test{operation, input})
							numbers = append(numbers, number)
						}
					}
					want := make([]result, len(tests))
					done := make(chan struct{})
					go func() {
						for i, t := range tests {
							want[i] = goAnswer(t)
						}
						close(done)
					}()
					got := w.answers(tests)
					<-done
					for i, t := range tests {
						all.add(k.name, numbers[i], t, want[i], got[i])
					}
				}
			})
		}
		group.Wait()
		fmt.Printf("%s: %d comparisons, %d with output, %d broken files only Rust refused, %d kinds of difference, slowest Go %d us and Rust %d us, %.0f s\n",
			k.name, all.cases.Load(), all.outputs.Load(), all.refused.Load(), len(all.findings), all.slowest[0], all.slowest[1], time.Since(start).Seconds())

		w := &worker{path: *rust}
		w.start()
		names := make([]string, 0, len(all.findings))
		for name := range all.findings {
			names = append(names, name)
		}
		slices.SortFunc(names, func(a, b string) int { return all.findings[b].count - all.findings[a].count })
		for i, name := range names {
			failed = true
			f := all.findings[name]
			fmt.Printf("\n  %d times, such as case %d: %s\n", f.count, f.number, name)
			if *out == "" || i >= 60 {
				continue
			}
			reduce(w, f)
			file := filepath.Join(*out, fmt.Sprintf("%s-%d-%d.bin", k.name, f.test.operation, f.number))
			if err := os.WriteFile(file, f.test.input, 0o644); err != nil {
				panic(err)
			}
			at := max(0, sharedPrefix(f.want.bytes, f.got.bytes)-40)
			fmt.Printf("    %s, %d bytes: %.500q\n", file, len(f.test.input), f.test.input)
			fmt.Printf("    Go   ...%.160q\n    Rust ...%.160q\n", f.want.bytes[at:], f.got.bytes[at:])
		}
		w.stop()
		if *out != "" {
			for i, language := range []string{"go", "rust"} {
				os.WriteFile(filepath.Join(*out, k.name+"-slowest-"+language+".bin"), all.slow[i].input, 0o644)
			}
		}
	}
	if failed {
		os.Exit(1)
	}
}
