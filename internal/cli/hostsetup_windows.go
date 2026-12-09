//go:build windows

package cli

import "errors"

// execProgram: Windows runs no sessions (its daemon is client-only).
func execProgram([]string) error {
	return errors.New("sessions don't run on Windows")
}
