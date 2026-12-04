# Báo cáo: thêm backend Rust (`api-rust`)

Ngày: 2026-12-04 · Nhánh: `api-rust` · Kế hoạch: [docs/plan/2026-12-04-add-rust-backend.md](docs/plan/2026-12-04-add-rust-backend.md)

## 1. Tóm tắt

- Thêm backend thứ năm **`api-rust`** (cổng **5400**, engine key **`RUST`**) để test biểu thức chính quy
  bằng crate [`regex`](https://docs.rs/regex) của Rust — thư viện regex chuẩn của hệ sinh thái Rust.
- Backend mới **đạt 46/46** bài kiểm tra của bộ conformance (`tests/contract`), không sửa bài kiểm tra
  nào cho vừa với engine.
- **Bốn backend cũ vẫn đạt 46/46** (đã chạy thật cả 5 server trên máy này).
- Có **thay đổi API contract** (thêm 3 bit option) và **thay đổi front-end** (đăng ký engine Rust) —
  chi tiết ở mục 3 và 5. Mọi thay đổi đều *chỉ bổ sung*, không phá vỡ tương thích.
- Có **một sửa lỗi ngoài phạm vi nhưng bắt buộc** ở `api-dotnet` (mục 4.2): `dotnet build` đang hỏng
  trên `main` vì một gói NuGet "floating" đã lên phiên bản mới.

## 2. Backend mới `api-rust`

| Hạng mục | Lựa chọn |
|---|---|
| Ngôn ngữ / framework | Rust (edition 2024, MSRV 1.89), axum 0.8 trên tokio |
| Engine regex | crate `regex` 1.13 (`RegexBuilder` trên `&str`) |
| Endpoint | `GET /` (302), `GET /api/capabilities` (cache 24 h), `POST /api/regex`, `GET /openapi/v1.json`, `GET /scalar/v1` |
| OpenAPI | `build.rs` nhúng **nguyên văn** tài liệu contract chuẩn (`docs/open-api/regex-tester-api.v1.yaml`) nên không bao giờ lệch contract |
| Timeout | 15 s regex (kiểm tra giữa các match — engine Rust đảm bảo thời gian tuyến tính) · 5 s request → HTTP 200 có `error`, không bao giờ 408 |
| Giới hạn body | > 8192 byte → 413 ProblemDetails *trước khi* parse, kể cả body dạng chunked |
| CORS | không bao giờ `*`; cho phép `https://regextester.github.io` + `ALLOW_CORS`; localhost chỉ khi không phải `ENVIRONMENT=production` |
| Telemetry | Cosmos DB qua REST + Entra ID (managed identity trên App Service, Azure CLI khi chạy local), không SDK, không key; khởi tạo đồng bộ có giới hạn 10 s; ghi kiểu fire-and-forget |
| Triển khai | binary tĩnh `x86_64-unknown-linux-musl` chạy trên App Service Linux (stack có sẵn `NODE|22-lts`) bằng startup command |
| Unit test | 9 test (`cargo test`) |

### Ánh xạ option

| Bit | Tên | Rust |
|---|---|---|
| 1 | IgnoreCase | `case_insensitive` (`i`) |
| 2 | Multiline | `multi_line` (`m`) |
| 16 | Singleline | `dot_matches_new_line` (`s`) |
| 32 | IgnorePatternWhitespace | `ignore_whitespace` (`x`) |
| 131072 | Ascii | `unicode(false)` (`-u`) |
| 32768 | ShowCaptures | tuỳ biến, bị loại trước khi biên dịch |
| 4194304 | **SwapGreed** *(mới)* | `swap_greed` (`U`) |
| 8388608 | **Crlf** *(mới)* | `crlf` (`R`) |
| 16777216 | **Octal** *(mới)* | `octal` |

Các bit còn lại được chấp nhận và bỏ qua (`supported: false`), đúng quy tắc contract. `defaultOptions` = 3.

## 3. Thay đổi API contract (cần anh xem)

**Thêm 3 bit option mới**, dành cho ba thiết lập của `RegexBuilder` chưa có bit:

| Giá trị | Tên | Ý nghĩa |
|---|---|---|
| 4194304 (`1<<22`) | `SwapGreed` | Đảo greedy ↔ lazy (`a*` thành lazy, `a*?` thành greedy) |
| 8388608 (`1<<23`) | `Crlf` | `^`/`$` coi `\r\n` là xuống dòng, `.` không khớp `\r` |
| 16777216 (`1<<24`) | `Octal` | Cho phép escape bát phân như `\141` (= `a`) |

- Làm đúng tiền lệ khi thêm 4 bit cho Java (`docs/plan/2026-07-25-java-pattern-flags.md`): bit lấy
  luỹ thừa 2 kế tiếp, bit 128 vẫn được giữ chỗ, vẫn nằm trong int32, `contractVersion` giữ `"1.0"`
  (thay đổi chỉ bổ sung).
- Cả bốn backend cũ đều liệt kê 3 bit mới với `supported: false` và lý do riêng cho từng engine
  (đã kiểm chứng thực tế: `\141` khớp `a` trên .NET/Node/Python nhưng Java cần `\0141`; `a$` khớp
  trước `\r\n` trên Java/Node nhưng không khớp trên .NET/Python).
- **Không đổi** schema, path hay quy tắc MUST nào của OpenAPI. Trong file YAML chuẩn chỉ cập nhật
  phần mô tả liệt kê engine/cổng.
- **Không cấp bit** cho `size_limit`, `dfa_size_limit`, `nest_limit`, `line_terminator(u8)` vì đó là
  giới hạn số/giá trị byte, không phải công tắc hành vi — đã ghi vào contract §7.

## 4. Thay đổi các backend hiện có

### 4.1 Registry option (do mục 3)

`api-dotnet/Models/RegExTesterOptions.cs`, `api-nodejs/src/services/capabilities.js`,
`api-python/src/options.py`, `api-java/.../options/RegexOptions.java`: mỗi file thêm 3 mục
`supported: false`. Không thay đổi hành vi khớp regex của engine nào.

### 4.2 Sửa lỗi build `api-dotnet` (ngoài phạm vi, nhưng bắt buộc)

`Microsoft.AspNetCore.OpenApi` được khai báo dạng `10.*`, hiện tự lên **10.0.15** và cần
`Microsoft.OpenApi >= 2.13.0`, trong khi project ghim 2.7.5 (vì một CVE) → lỗi NU1605 làm
**`dotnet build` hỏng ngay trên `main`**. CI chưa chạy lại từ tháng 8 nên chưa ai thấy; nếu không sửa,
nhánh `dotnet` của contract test sẽ đỏ trên mọi PR (kể cả PR này) và chặn mọi deploy. Đã nâng pin lên
**2.13.0** (vẫn cao hơn mức vá CVE 2.7.5), có ghi chú trong csproj và TASK-37.

## 5. Thay đổi front-end (`ui-vuejs`)

- Thêm `src/config.rust.js` (cấu hình dự phòng, link tài liệu cú pháp `docs.rs/regex`).
- Đăng ký trong `src/config.js`: `RUST`, tên `Rust`, `Index: 4` (giá trị cuối trong URL chia sẻ).
- Thêm `VITE_API_RUST` vào `.env` (`http://localhost:5400`) và `.env.production`.
- **Không sửa component**: option tự hiển thị từ `GET /api/capabilities`.
- ⚠️ `.env.production` đang dùng host **tạm** `https://regex-tester-api-rust.azurewebsites.net` vì app
  Azure chưa được tạo (xem mục 9).

## 6. Bộ conformance test

- Thêm nhóm "Rust regex option bits" (4 test) vào `tests/contract/src/specs/options.spec.js`: mọi
  engine phải chấp nhận 3 bit mới không lỗi; hành vi chỉ được kiểm tra trên engine báo `supported`.
- Tổng: **46 test / 10 file** (trước đây 42). Thêm script `npm run test:rust`.
- Không sửa test cũ nào để "chiều" engine Rust.

## 7. CI/CD

- `contract-tests.yml`: thêm `rust` / 5400 vào ma trận (cache cargo, build, chạy). Từ nay **5 engine**
  cùng chặn mọi deploy.
- Mới `deploy-api-rust.yml`: chạy sau khi test xanh, build binary musl tĩnh, deploy bằng
  `azure/webapps-deploy@v3` với startup command. **Không thêm secret mới** (chỉ `AZURE_CREDENTIALS`).

## 8. Tài liệu

`api-rust/ARCHITECTURE.md`, `docs/design/api-rust.md`, `docs/design/api-contract.md` (§3, §6, §7),
`docs/open-api/api-rust.v1.json` + README, `README.md`, `ARCHITECTURE.md`, `DEPLOYMENT.md`,
`CLAUDE.md`, tài liệu thiết kế từng engine (bit mới), `tests/contract/README.md`, tham chiếu của skill
`add-engine`/`update-be`, kế hoạch + 6 task (TASK-32 … TASK-37).

## 9. Việc anh cần làm trước / sau khi merge

1. **Tạo App Service** `regex-tester-api-rust` (Linux, stack `NODE|22-lts`, resource group
   `regex-tester`, plan S1, centralus) — lệnh đầy đủ ở `DEPLOYMENT.md`. Em **không** tạo tài nguyên
   Azure.
2. Đặt app settings: `ENVIRONMENT=production` (bắt buộc, nếu không localhost vẫn được CORS),
   `COSMOS_ENDPOINT`, `SCM_DO_BUILD_DURING_DEPLOYMENT=false`; bật system-assigned managed identity và
   gán role *Cosmos DB Built-in Data Contributor* như 4 backend kia.
3. Nếu Azure cấp hostname dạng `...-<hash>.centralus-01.azurewebsites.net` (như python/java), **sửa
   `VITE_API_RUST` trong `ui-vuejs/.env.production`** trước khi deploy front-end; nếu không, engine
   Rust trên trang chính sẽ báo không kết nối được API.
4. PR này **chưa merge** theo yêu cầu. Khi merge, các workflow deploy sẽ chạy (deploy Rust sẽ lỗi nếu
   app Azure chưa tồn tại).

## 10. Khác biệt hành vi của engine Rust (đã ghi trong contract §7)

- **Không hỗ trợ look-around và backreference** (`(?=…)`, `(?<=…)`, `\1`) → trả lỗi biên dịch
  (HTTP 200, trường `error`). Đây là thiết kế của crate để đảm bảo thời gian tuyến tính.
- `Ascii` tắt Unicode như `(?-u)`; khi đó mẫu có thể khớp UTF-8 không hợp lệ (`.`, `[^a]`) bị từ chối
  với lỗi "pattern can match invalid UTF-8" — giữ đúng hành vi gốc của `regex::Regex`.
- Replace dùng **cú pháp gốc của Rust**: `$1`, `${1}`, `$name`, `${name}`, `$$`; `$1a` là nhóm tên
  `1a` (rỗng) → phải viết `${1}a`; nhóm không tồn tại → chuỗi rỗng, không báo lỗi.
- `index`/`length` tính theo **UTF-16 code unit** (giống .NET/Node/Java và trình duyệt);
  api-python vốn tính theo code point.
- `captures` = `single` (crate chỉ giữ lần bắt cuối của nhóm lặp).
- Tên nhóm cho phép `_`, `.`, `[`, `]` (khác Java).

## 11. Kết quả kiểm chứng

| Kiểm tra | Kết quả |
|---|---|
| Conformance suite — api-dotnet (5000) | 46/46 ✅ |
| Conformance suite — api-nodejs (5100) | 46/46 ✅ |
| Conformance suite — api-python (5200) | 46/46 ✅ |
| Conformance suite — api-java (5300) | 46/46 ✅ |
| Conformance suite — api-rust (5400) | 46/46 ✅ |
| Binary musl tĩnh (đúng lệnh của workflow deploy) chạy trong container `node:22-bookworm-slim`, `PORT=8080`, `ENVIRONMENT=production` | 46/46 ✅, không phản chiếu origin localhost |
| `cargo test` | 9/9 ✅ |
| Telemetry trỏ vào endpoint không tới được | server vẫn khởi động, trả HTTP 200 đúng sau 5,2 s ✅ |
| Body 9000 byte dạng chunked | 413 `application/problem+json` ✅ |
| `npm run build-prod` (front-end) | ✅ |
| Trình duyệt (Edge headless): chọn Rust, option hiển thị từ capabilities, SwapGreed có tác dụng, bit SwapGreed giữ nguyên trong URL qua vòng Rust → Java → Rust, lỗi look-around hiển thị | ✅ |

## 12. Hạn chế và đề xuất tiếp theo

- **Chưa kiểm chứng deploy thật lên Azure** (app chưa tồn tại); đã mô phỏng bằng Docker như trên.
- Đã kiểm tra MSRV: `cargo build` + `cargo test` chạy được trên Rust 1.89 (container `rust:1.89`).
- Thông báo lỗi của crate `regex` có nhiều dòng với dấu `^` chỉ vị trí lỗi; giao diện hiện gộp thành
  một dòng nên dấu `^` mất căn chỉnh. Có thể thêm `white-space: pre-wrap` cho `.error-message` —
  em chưa làm vì sẽ đổi giao diện của mọi engine.
- `/scalar/v1` tải Scalar từ CDN jsDelivr (giống cách các trang Scalar độc lập hoạt động).

## 13. Vấn đề có sẵn phát hiện trong lúc làm (chưa sửa, ngoài phạm vi)

1. `DEPLOYMENT.md` §2 ghi App Service plan S1, nhưng §9/§10 lại ghi F1.
2. `DEPLOYMENT.md` §3: đoạn "Nothing in CI sets this… Verify it with" về `ENVIRONMENT` nằm lạc trong ghi chú cold-start của api-nodejs.
3. CORS của api-nodejs: tài liệu riêng ghi localhost được phép ở mọi môi trường, tài liệu gốc ghi chỉ ở development.
4. `conventions.md` có dòng "Do not collect client IPs" bị lặp; `new-engine-checklist.md` còn dùng "connection string" cho telemetry.
5. Cách liệt kê group khác nhau giữa các engine và chưa được tài liệu hoá: .NET đưa cả group `"0"` và group không tham gia khớp vào `groups[]`; Node đưa group không tham gia với `value: null`; Python/Java/Rust bỏ qua cả hai.
