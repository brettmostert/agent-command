package tailnettest

import (
	"net/http"
	"testing"
)

func TestControlServes(t *testing.T) {
	c := Control(t, true)
	resp, err := http.Get(c.HTTPTestServer.URL + "/key?v=1")
	if err != nil {
		t.Fatal(err)
	}
	resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		t.Errorf("its key: %s", resp.Status)
	}
}
