// Sinh vector tham chieu cho test ma hoa Zalo (doc lap voi ban Rust).
// Chay: go run tests/vectors.go > tests/vectors.rs
package main

import (
	"bytes"
	"compress/zlib"
	"crypto/aes"
	"crypto/cipher"
	"crypto/md5"
	"encoding/base64"
	"encoding/hex"
	"fmt"
	"strings"
)

func pkcs7(b []byte) []byte {
	n := 16 - len(b)%16
	return append(b, bytes.Repeat([]byte{byte(n)}, n)...)
}

func cbcEnc(key, plain []byte) []byte {
	blk, _ := aes.NewCipher(key)
	p := pkcs7(append([]byte{}, plain...))
	out := make([]byte, len(p))
	cipher.NewCBCEncrypter(blk, make([]byte, 16)).CryptBlocks(out, p)
	return out
}

func main() {
	// zcid = AES-256-CBC(key = chuoi UTF-8, IV 0) -> HEX IN HOA
	zcid := strings.ToUpper(hex.EncodeToString(cbcEnc([]byte("3FC4F0D2AB50057BCE0D90D9187A22B1"), []byte("30,abc-imei,1700000000000"))))
	// encrypt key: chan(md5(zcid_ext) IN HOA)[:8] + chan(zcid)[:12] + dao(le(zcid))[:12]
	n := strings.ToUpper(fmt.Sprintf("%x", md5.Sum([]byte("a1b2c3"))))
	var nEven, aEven, aOdd []byte
	for i := 0; i < len(n); i++ {
		if i%2 == 0 {
			nEven = append(nEven, n[i])
		}
	}
	for i := 0; i < len(zcid); i++ {
		if i%2 == 0 {
			aEven = append(aEven, zcid[i])
		} else {
			aOdd = append(aOdd, zcid[i])
		}
	}
	for i, j := 0, len(aOdd)-1; i < j; i, j = i+1, j-1 {
		aOdd[i], aOdd[j] = aOdd[j], aOdd[i]
	}
	encKey := string(nEven[:8]) + string(aEven[:12]) + string(aOdd[:12])

	// encodeAES voi khoa base64 (zpw_enk 16 byte)
	secret := []byte("0123456789abcdef")
	secretB64 := base64.StdEncoding.EncodeToString(secret)
	enc := base64.StdEncoding.EncodeToString(cbcEnc(secret, []byte(`{"a":1,"b":"xin chào"}`)))

	// event websocket: zlib(JSON) -> AES-256-GCM nonce 16 byte, aad 16 byte
	gk := []byte("abcdefghijklmnopqrstuvwxyz012345")
	var z bytes.Buffer
	w := zlib.NewWriter(&z)
	w.Write([]byte(`{"data":{"msgs":[{"msgId":"1","uidFrom":"42","idTo":"0","dName":"Anh","content":"xin chào bot","ts":"1"}]}}`))
	w.Close()
	blk, _ := aes.NewCipher(gk)
	g, _ := cipher.NewGCMWithNonceSize(blk, 16)
	iv := []byte("IVIVIVIVIVIVIV16")
	aad := []byte("AADAADAADAADAA16")
	ct := g.Seal(nil, iv, z.Bytes(), aad)
	ev := base64.StdEncoding.EncodeToString(append(append(append([]byte{}, iv...), aad...), ct...))

	fmt.Println("// Sinh tu tests/vectors.go (Go crypto), khong sua tay.")
	fmt.Printf("const ZCID_REF: &str = %q;\n", zcid)
	fmt.Printf("const ENCKEY_REF: &str = %q;\n", encKey)
	fmt.Printf("const SECRET_B64: &str = %q;\n", secretB64)
	fmt.Printf("const ENC_B64_REF: &str = %q;\n", enc)
	fmt.Printf("const GCM_KEY_B64: &str = %q;\n", base64.StdEncoding.EncodeToString(gk))
	fmt.Printf("const GCM_EVENT_REF: &str = %q;\n", ev)
}
