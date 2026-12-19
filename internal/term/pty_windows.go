//go:build windows

package term

import (
	"fmt"
	"math"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"sync"
	"syscall"
	"unsafe"

	"golang.org/x/sys/windows"

	"github.com/brettmostert/agent-command/internal/proc"
)

var procUpdateProcThreadAttribute = windows.NewLazySystemDLL("kernel32.dll").NewProc("UpdateProcThreadAttribute")

func attachPseudoConsole(al *windows.ProcThreadAttributeListContainer, hpcon windows.Handle) error {
	r1, _, err := procUpdateProcThreadAttribute.Call(
		uintptr(unsafe.Pointer(al.List())), // #nosec G103 -- Win32 UpdateProcThreadAttribute attribute list pointer
		0,
		windows.PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
		uintptr(hpcon),
		unsafe.Sizeof(hpcon),
		0,
		0,
	)
	if r1 == 0 {
		return err
	}
	return nil
}

type conPTY struct {
	hpcon  windows.Handle
	job    windows.Handle
	procH  windows.Handle
	thread windows.Handle
	pid    uint32
	inW    *os.File
	outR   *os.File

	closeConOnce sync.Once
	closeOnce    sync.Once
}

func startPTY(argv []string, dir string, env []string, ws winsize) (hostPTY, error) {
	if len(argv) == 0 {
		return nil, fmt.Errorf("conpty: empty command")
	}
	launch := wrapWindowsBatch(argv)

	var inR, inW, outR, outW windows.Handle
	if err := windows.CreatePipe(&inR, &inW, nil, 0); err != nil {
		return nil, fmt.Errorf("conpty: create input pipe: %w", err)
	}
	if err := windows.CreatePipe(&outR, &outW, nil, 0); err != nil {
		_ = windows.CloseHandle(inR)
		_ = windows.CloseHandle(inW)
		return nil, fmt.Errorf("conpty: create output pipe: %w", err)
	}

	var hpcon windows.Handle
	coord := windows.Coord{X: clampInt16(ws.Cols), Y: clampInt16(ws.Rows)}
	if err := windows.CreatePseudoConsole(coord, inR, outW, 0, &hpcon); err != nil {
		_ = windows.CloseHandle(inR)
		_ = windows.CloseHandle(inW)
		_ = windows.CloseHandle(outR)
		_ = windows.CloseHandle(outW)
		return nil, fmt.Errorf("conpty: create pseudo console: %w", err)
	}
	// The pseudo-console duplicated the endpoints it uses; close our copies so
	// closing the pseudo-console delivers EOF on outR.
	_ = windows.CloseHandle(inR)
	_ = windows.CloseHandle(outW)

	al, err := windows.NewProcThreadAttributeList(1)
	if err != nil {
		windows.ClosePseudoConsole(hpcon)
		_ = windows.CloseHandle(inW)
		_ = windows.CloseHandle(outR)
		return nil, fmt.Errorf("conpty: attribute list: %w", err)
	}
	defer al.Delete()

	if err := attachPseudoConsole(al, hpcon); err != nil {
		windows.ClosePseudoConsole(hpcon)
		_ = windows.CloseHandle(inW)
		_ = windows.CloseHandle(outR)
		return nil, fmt.Errorf("conpty: attach pseudo console: %w", err)
	}

	var si windows.StartupInfoEx
	si.Cb = uint32(unsafe.Sizeof(si))
	// Setting STARTF_USESTDHANDLES with zero std handles stops Windows from
	// leaking a parent's redirected stdin/stdout/stderr pipes (e.g. a background
	// service or CI runner) into the child, forcing all stdio through ConPTY.
	si.Flags = windows.STARTF_USESTDHANDLES
	si.ProcThreadAttributeList = al.List()

	cmdLine := windows.ComposeCommandLine(launch)
	cmdPtr, err := windows.UTF16PtrFromString(cmdLine)
	if err != nil {
		windows.ClosePseudoConsole(hpcon)
		_ = windows.CloseHandle(inW)
		_ = windows.CloseHandle(outR)
		return nil, err
	}
	var dirPtr *uint16
	if dir != "" {
		dirPtr, err = windows.UTF16PtrFromString(dir)
		if err != nil {
			windows.ClosePseudoConsole(hpcon)
			_ = windows.CloseHandle(inW)
			_ = windows.CloseHandle(outR)
			return nil, err
		}
	}
	var envBlock *uint16
	if len(env) > 0 {
		b := createEnvBlock(env)
		envBlock = &b[0]
	}

	flags := uint32(windows.EXTENDED_STARTUPINFO_PRESENT | windows.CREATE_UNICODE_ENVIRONMENT | windows.CREATE_SUSPENDED)
	var pi windows.ProcessInformation
	if err := windows.CreateProcess(nil, cmdPtr, nil, nil, false, flags, envBlock, dirPtr, &si.StartupInfo, &pi); err != nil {
		windows.ClosePseudoConsole(hpcon)
		_ = windows.CloseHandle(inW)
		_ = windows.CloseHandle(outR)
		return nil, fmt.Errorf("conpty: start %q: %w", launch[0], err)
	}

	// Assign the suspended child to a Job Object so Hangup / teardown cleans up
	// the entire descendant process tree (matching Unix process groups).
	job, jobErr := createKillOnCloseJob()
	if jobErr == nil {
		if err := windows.AssignProcessToJobObject(job, pi.Process); err != nil {
			_ = windows.CloseHandle(job)
			job = 0
		}
	}
	if _, err := windows.ResumeThread(pi.Thread); err != nil {
		_ = windows.TerminateProcess(pi.Process, 1)
		if job != 0 {
			_ = windows.CloseHandle(job)
		}
		_ = windows.CloseHandle(pi.Thread)
		_ = windows.CloseHandle(pi.Process)
		windows.ClosePseudoConsole(hpcon)
		_ = windows.CloseHandle(inW)
		_ = windows.CloseHandle(outR)
		return nil, fmt.Errorf("conpty: resume thread: %w", err)
	}

	return &conPTY{
		hpcon:  hpcon,
		job:    job,
		procH:  pi.Process,
		thread: pi.Thread,
		pid:    pi.ProcessId,
		inW:    os.NewFile(uintptr(inW), "conpty-in"),
		outR:   os.NewFile(uintptr(outR), "conpty-out"),
	}, nil
}

func createKillOnCloseJob() (windows.Handle, error) {
	job, err := windows.CreateJobObject(nil, nil)
	if err != nil {
		return 0, err
	}
	var info windows.JOBOBJECT_EXTENDED_LIMIT_INFORMATION
	info.BasicLimitInformation.LimitFlags = windows.JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
	_, err = windows.SetInformationJobObject(
		job,
		windows.JobObjectExtendedLimitInformation,
		uintptr(unsafe.Pointer(&info)), // #nosec G103 -- Win32 SetInformationJobObject struct pointer
		uint32(unsafe.Sizeof(info)),
	)
	if err != nil {
		_ = windows.CloseHandle(job)
		return 0, err
	}
	return job, nil
}

// wrapWindowsBatch wraps .cmd/.bat shims (such as npm-installed claude.cmd) in
// cmd.exe /c so CreateProcessW can launch them inside ConPTY.
func wrapWindowsBatch(argv []string) []string {
	ext := strings.ToLower(filepath.Ext(argv[0]))
	if ext != ".cmd" && ext != ".bat" {
		return argv
	}
	comspec := os.Getenv("COMSPEC")
	if comspec == "" {
		comspec = `C:\Windows\System32\cmd.exe`
	}
	out := make([]string, 0, len(argv)+2)
	out = append(out, comspec, "/c")
	out = append(out, argv...)
	return out
}

func createEnvBlock(env []string) []uint16 {
	// Windows requires a sorted, case-insensitive, NUL-separated UTF-16 block
	// ending with an extra NUL.
	clean := make([]string, 0, len(env))
	seen := map[string]int{}
	for _, kv := range env {
		k, _, ok := strings.Cut(kv, "=")
		if !ok || k == "" {
			continue
		}
		lk := strings.ToLower(k)
		if idx, exists := seen[lk]; exists {
			clean[idx] = kv
		} else {
			seen[lk] = len(clean)
			clean = append(clean, kv)
		}
	}
	sort.Slice(clean, func(i, j int) bool {
		ki, _, _ := strings.Cut(clean[i], "=")
		kj, _, _ := strings.Cut(clean[j], "=")
		return strings.ToLower(ki) < strings.ToLower(kj)
	})
	var out []uint16
	for _, kv := range clean {
		u, err := syscall.UTF16FromString(kv)
		if err != nil {
			continue
		}
		out = append(out, u...)
	}
	if len(out) == 0 {
		out = append(out, 0)
	}
	out = append(out, 0)
	return out
}

func clampInt16(v uint16) int16 {
	if v == 0 {
		return 1
	}
	if v > math.MaxInt16 {
		return math.MaxInt16
	}
	return int16(v)
}

func (c *conPTY) closeConsole() {
	c.closeConOnce.Do(func() {
		if c.hpcon != 0 {
			windows.ClosePseudoConsole(c.hpcon)
		}
	})
}

func (c *conPTY) Read(p []byte) (int, error)  { return c.outR.Read(p) }
func (c *conPTY) Write(p []byte) (int, error) { return c.inW.Write(p) }

func (c *conPTY) Resize(ws winsize) error {
	if c.hpcon == 0 {
		return nil
	}
	return windows.ResizePseudoConsole(c.hpcon, windows.Coord{X: clampInt16(ws.Cols), Y: clampInt16(ws.Rows)})
}

func (c *conPTY) Hangup(_ <-chan struct{}) {
	if c.job != 0 {
		_ = windows.TerminateJobObject(c.job, 1)
	} else if c.procH != 0 {
		_ = windows.TerminateProcess(c.procH, 1)
	}
	c.closeConsole()
}

func (c *conPTY) Wait() error {
	_, err := windows.WaitForSingleObject(c.procH, windows.INFINITE)
	// Closing the pseudo-console once the root process exits lets outR drain
	// any buffered output and return EOF cleanly.
	c.closeConsole()
	if err != nil {
		return err
	}
	var code uint32
	if err := windows.GetExitCodeProcess(c.procH, &code); err == nil && code != 0 {
		return fmt.Errorf("exit status %d", code)
	}
	return nil
}

// Front inspects the ConPTY process tree (Windows has no POSIX TIOCGPGRP) to
// identify the deepest active child process running under the shell.
func (c *conPTY) Front() (Front, bool) {
	if c.pid == 0 {
		return Front{}, false
	}
	child := deepestChildProcess(c.pid)
	if child == 0 {
		return Front{Shell: true}, true
	}
	p, err := proc.Lookup(int(child))
	if err != nil {
		return Front{Shell: true}, true
	}
	args := p.Args
	if len(args) == 0 && p.Comm != "" {
		args = []string{p.Comm}
	}
	if len(args) == 0 {
		return Front{Shell: true}, true
	}
	return Front{Name: programName(args)}, true
}

func deepestChildProcess(root uint32) uint32 {
	snap, err := windows.CreateToolhelp32Snapshot(windows.TH32CS_SNAPPROCESS, 0)
	if err != nil {
		return 0
	}
	defer func() { _ = windows.CloseHandle(snap) }()

	type childInfo struct {
		pid  uint32
		name string
	}
	children := map[uint32][]childInfo{}
	var entry windows.ProcessEntry32
	entry.Size = uint32(unsafe.Sizeof(entry))
	if err := windows.Process32First(snap, &entry); err != nil {
		return 0
	}
	for {
		name := strings.ToLower(windows.UTF16ToString(entry.ExeFile[:]))
		if name != "conhost.exe" && name != "openconsole.exe" {
			children[entry.ParentProcessID] = append(children[entry.ParentProcessID], childInfo{
				pid:  entry.ProcessID,
				name: name,
			})
		}
		if err := windows.Process32Next(snap, &entry); err != nil {
			break
		}
	}
	// BFS from root, preferring the deepest non-conhost descendant.
	type node struct {
		pid   uint32
		depth int
	}
	q := []node{{pid: root, depth: 0}}
	seen := map[uint32]bool{root: true}
	var best uint32
	bestDepth := 0
	for len(q) > 0 {
		cur := q[0]
		q = q[1:]
		for _, ch := range children[cur.pid] {
			if seen[ch.pid] {
				continue
			}
			seen[ch.pid] = true
			d := cur.depth + 1
			if d >= bestDepth {
				bestDepth = d
				best = ch.pid
			}
			q = append(q, node{pid: ch.pid, depth: d})
		}
	}
	return best
}

func (c *conPTY) Close() error {
	c.closeOnce.Do(func() {
		c.closeConsole()
		if c.inW != nil {
			_ = c.inW.Close()
		}
		if c.outR != nil {
			_ = c.outR.Close()
		}
		if c.job != 0 {
			_ = windows.CloseHandle(c.job)
		}
		if c.thread != 0 {
			_ = windows.CloseHandle(c.thread)
		}
		if c.procH != 0 {
			_ = windows.CloseHandle(c.procH)
		}
	})
	return nil
}
