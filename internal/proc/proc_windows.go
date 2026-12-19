//go:build windows

package proc

import (
	"errors"
	"syscall"
	"unsafe"

	"golang.org/x/sys/windows"
)

// processCommandLineInformation is NtQueryInformationProcess class 60 (Windows 8.1+).
const processCommandLineInformation = 60

// Lookup reads a process's parent PID, executable name and command-line
// arguments using Win32 Toolhelp32 + NtQueryInformationProcess.
func Lookup(pid int) (Proc, error) {
	if pid <= 0 {
		return Proc{}, errors.New("no such process")
	}
	want := uint32(pid) // #nosec G115 -- pid > 0 checked above
	snap, err := windows.CreateToolhelp32Snapshot(windows.TH32CS_SNAPPROCESS, 0)
	if err != nil {
		return Proc{}, err
	}
	defer func() { _ = windows.CloseHandle(snap) }()

	var entry windows.ProcessEntry32
	entry.Size = uint32(unsafe.Sizeof(entry))
	if err := windows.Process32First(snap, &entry); err != nil {
		return Proc{}, err
	}
	var found *windows.ProcessEntry32
	for {
		if entry.ProcessID == want {
			cp := entry
			found = &cp
			break
		}
		if err := windows.Process32Next(snap, &entry); err != nil {
			break
		}
	}
	if found == nil {
		return Proc{}, errors.New("no such process")
	}

	comm := windows.UTF16ToString(found.ExeFile[:])
	p := Proc{
		Pid:  pid,
		PPid: int(found.ParentProcessID),
		Comm: comm,
	}
	if args, err := processCommandLine(want); err == nil && len(args) > 0 {
		p.Args = args
	} else if comm != "" {
		p.Args = []string{comm}
	}
	return p, nil
}

func processCommandLine(pid uint32) ([]string, error) {
	h, err := windows.OpenProcess(windows.PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
	if err != nil {
		return nil, err
	}
	defer func() { _ = windows.CloseHandle(h) }()

	var retLen uint32
	buf := make([]byte, 512)
	for range 3 {
		bufLen := uint32(len(buf)) // #nosec G115 -- len(buf) is bounded by 1<<20
		err = windows.NtQueryInformationProcess(
			h,
			processCommandLineInformation,
			unsafe.Pointer(&buf[0]), // #nosec G103 -- Win32 NtQueryInformationProcess output buffer
			bufLen,
			&retLen,
		)
		if err == nil {
			break
		}
		if retLen > bufLen && retLen <= 1<<20 {
			buf = make([]byte, retLen)
			continue
		}
		return nil, err
	}
	if err != nil {
		return nil, err
	}
	us := (*windows.NTUnicodeString)(unsafe.Pointer(&buf[0])) // #nosec G103 -- NtQueryInformationProcess returns NTUnicodeString header
	if us.Length == 0 || us.Buffer == nil {
		return nil, errors.New("empty command line")
	}
	n := int(us.Length / 2)
	u16 := unsafe.Slice(us.Buffer, n) // #nosec G103 -- Win32 UNICODE_STRING UTF-16 buffer of length us.Length/2
	cmdLine := windows.UTF16ToString(u16)
	if cmdLine == "" {
		return nil, errors.New("empty command line")
	}
	return splitWindowsCommandLine(cmdLine)
}

func splitWindowsCommandLine(cmdLine string) ([]string, error) {
	ptr, err := syscall.UTF16PtrFromString(cmdLine)
	if err != nil {
		return nil, err
	}
	var argc int32
	argv, err := windows.CommandLineToArgv(ptr, &argc)
	if err != nil {
		return nil, err
	}
	defer func() { _, _ = windows.LocalFree(windows.Handle(unsafe.Pointer(argv))) }() // #nosec G103 -- Win32 CommandLineToArgv allocation freed with LocalFree
	if argc <= 0 {
		return nil, nil
	}
	out := make([]string, 0, int(argc))
	for i := range int(argc) {
		out = append(out, windows.UTF16PtrToString(&argv[i][0]))
	}
	return out, nil
}
