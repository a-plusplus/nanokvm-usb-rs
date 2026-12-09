# Hardware & CH9329 Protocol Reference

本ドキュメントは、Sipeed NanoKVM-USB（CH340 + CH9329）をクリーンルーム設計で制御するために整理した公開ハードウェア仕様・通信プロトコルメモです。

---

## 1. ハードウェア構成

| 要素 | 仕様・備考 |
| :--- | :--- |
| USB-UART ブリッジ | WCH **CH340** (`VID: 0x1A86`, `PID: 0x7523`) |
| UART-USB HID チップ | WCH **CH9329** (実機確認 Chip Version: `0x38`) |
| シリアル通信条件 | **57600 bps**, 8N1, フロー制御なし（※データシート初期値の 9600 bps ではなく、NanoKVM-USB は 57600 bps がデフォルト） |
| HDMI キャプチャ | UVC (USB Video Class) デバイス。USB 2.0 帯域で 1920x1080 高フレームレートを得るには **MJPEG** フォーマットを優先選択する |

---

## 2. CH9329 バイナリパケット構造

すべてのコマンドは以下のフレーム形式で送受信されます（実装: `src/protocol/packet.rs`）。

```text
+------+------+------+------+------+------------+----------+
| 0x57 | 0xAB | ADDR | CMD  | LEN  | DATA (N B) | CHECKSUM |
+------+------+------+------+------+------------+----------+
```

- **Header**: `0x57, 0xAB` 固定
- **ADDR**: デバイスアドレス（通常 `0x00`）
- **CMD**: コマンド ID
  - `0x01`: `CMD_GET_INFO` — チップバージョン・ターゲット USB 接続状態（応答 `0x81`、バイト6が `0x01` で `CONNECTED`）
  - `0x02`: `CMD_SEND_KB_GENERAL_DATA` — 標準キーボード 8 バイト HID レポート
  - `0x04`: `CMD_SEND_MS_ABS_DATA` — 絶対座標マウス 7 バイト HID レポート
  - `0x05`: `CMD_SEND_MS_REL_DATA` — 相対座標マウス 5 バイト HID レポート
- **LEN**: `DATA` のバイト長
- **CHECKSUM**: `Header` から `DATA` 末尾までの全バイトの 8-bit 加算（wrapping sum）

---

## 3. HID レポート形式

### キーボード (`CMD: 0x02`, `LEN: 8`)
```text
[Modifiers, 0x00 (Reserved), Key0, Key1, Key2, Key3, Key4, Key5]
```
- `Modifiers`: Bit0=`LCtrl`, Bit1=`LShift`, Bit2=`LAlt`, Bit3=`LGui`, Bit4=`RCtrl`, Bit5=`RShift`, Bit6=`RAlt`, Bit7=`RGui`
- `Key0..Key5`: 最大 6 キー同時押し（6KRO）の USB HID Usage ID（未押下は `0x00`）

### 絶対座標マウス (`CMD: 0x04`, `LEN: 7`)
```text
[0x02 (Mode), Buttons, X_lo, X_hi, Y_lo, Y_hi, Wheel]
```
- `Buttons`: Bit0=Left, Bit1=Right, Bit2=Middle
- `X`, `Y`: `0..=4095` の Little-Endian 16-bit 符号なし整数（ターゲット画面左上 `(0, 0)` 〜 右下 `(4095, 4095)`）
- `Wheel`: 符号付き 8-bit（正=上スクロール、負=下スクロール）

### 相対座標マウス (`CMD: 0x05`, `LEN: 5`)
```text
[0x01 (Mode), Buttons, dX, dY, Wheel]
```
- `dX`, `dY`, `Wheel`: 符号付き 8-bit (`-127..=127`)
- マウスジグラー（スリープ防止）ではカーソル位置を飛ばさないよう、絶対座標ではなく相対移動（`+1` / `-1` 交互）を使用します。

---

## 4. クリーンルーム設計方針

- 公式クライアント (`sipeed/NanoKVM-USB`) は GPL-3.0 です。
- 本プロジェクトは **MIT License** で公開するため、公式クライアントのソースコードは参照・流用せず、公開データシート仕様と独自実装のみを採用しています。
