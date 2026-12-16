"""DCB <-> Ezviz.

DCB chay: venv\\Scripts\\python.exe -I dcb_ezviz.py  (khong co doi so)
Vao (stdin, 1 JSON): {"op", "account", "password", "feature_code", "token", "mfa_channel", "code",
                      "serial", "limit", "url", "out", "enable", "verify_code"}
Ra (stdout, 1 JSON): {"ok": bool, "reason": str, "msg": str, "token": {...}|null, ...du lieu}
Mat khau chi di qua stdin, khong bao gio in ra / ghi log. Thu vien bi tat log hoan toan.
"""
import json
import logging
import sys

logging.disable(logging.CRITICAL)

JPEG = b"\xff\xd8"


def cam_tz(c, serial):
    """Mui gio cai tren cam (Ezviz ghi gio bao dong theo dong ho cua cam; Tang 3 dang de mui gio khac VN)."""
    try:
        from pyezvizapi._shared.alarm_time import parse_timezone_value
        rec = c.get_device_records(serial)
        raw = getattr(rec, "raw", None) or {}
        return parse_timezone_value(((raw.get("STATUS") or {}).get("optionals") or {}).get("timeZone"))
    except Exception:
        return None


def local_alarm_time(a, tz):
    """Gio bao dong theo gio MAY: thu vien chuan hoa theo mui gio cam (xu ly ca moc epoch ghi theo dong ho cam)."""
    if tz is None:
        return None
    try:
        from pyezvizapi._shared.alarm_time import normalize_alarm_time
        dt_local, _utc, _s = normalize_alarm_time(a, tz)
        return dt_local.astimezone().strftime("%Y-%m-%d %H:%M:%S") if dt_local else None
    except Exception:
        return None


def alarm_local(d):
    """Gio bao dong gan nhat theo gio MAY. "last_alarm_time" cua thu vien theo mui gio cai tren tung cam
    (15/12: Tang 3 de UTC -> 06:39 thay vi 13:39; Cam Tang 1 dung gio VN). "Seconds_Last_Trigger" tinh tu
    moc UTC nen khong phu thuoc mui gio cam -> gio may = bay gio - so giay."""
    from datetime import datetime, timedelta
    sec = d.get("Seconds_Last_Trigger")
    if isinstance(sec, (int, float)) and sec >= 0:
        return (datetime.now() - timedelta(seconds=float(sec))).strftime("%Y-%m-%d %H:%M:%S")
    return d.get("last_alarm_time")


def out(obj):
    # ASCII JSON (\uXXXX): khong phu thuoc bang ma console cua Windows
    sys.stdout.buffer.write(json.dumps(obj, ensure_ascii=True, default=str).encode("ascii"))
    sys.stdout.flush()


def find(obj, pred, acc):
    """Tim de quy moi dict thoa pred."""
    if isinstance(obj, dict):
        if pred(obj):
            acc.append(obj)
        for v in obj.values():
            find(v, pred, acc)
    elif isinstance(obj, list):
        for v in obj:
            find(v, pred, acc)
    return acc


def first_url(obj):
    if isinstance(obj, str):
        return obj if obj.startswith("http") else None
    if isinstance(obj, dict):
        for k in ("picUrl", "captureUrl", "url", "pictureUrl", "picurl"):
            v = obj.get(k)
            if isinstance(v, str) and v.startswith("http"):
                return v
        obj = list(obj.values())
    if isinstance(obj, list):
        for v in obj:
            u = first_url(v)
            if u:
                return u
    return None


def client_for(req):
    from pyezvizapi.client import EzvizClient

    kw = {}
    if req.get("token"):
        kw["token"] = req["token"]
    return EzvizClient(
        req.get("account") or None,
        req.get("password") or None,
        feature_code=req.get("feature_code") or None,
        **kw,
    )


def save_image(c, url, serial, verify_code, path):
    kw = {}
    if verify_code:
        kw["encryption_key"] = verify_code
    data = c.download_alarm_image(url, serial, **kw)
    if not data or b"hikencodepicture" in data[:64] or not data.startswith(JPEG):
        return {"ok": False, "reason": "encrypted", "msg": "ảnh bị mã hoá"}
    with open(path, "wb") as f:
        f.write(data)
    return {"ok": True, "path": path, "bytes": len(data)}


def run(req):
    from pyezvizapi.exceptions import EzvizAuthVerificationCode, EzvizLoginError, PyEzvizError

    op = req.get("op")
    c = client_for(req)
    res = {"ok": True}
    try:
        if op == "login":
            kw = {}
            if req.get("mfa_channel") in (1, 3):
                kw["mfa_channel"] = req["mfa_channel"]
            c.login(sms_code=req.get("code") or None, **kw)
            res["msg"] = "đăng nhập được"
        elif op == "list":
            c.login()
            cams = c.load_cameras(refresh=True)
            res["cams"] = [
                {
                    "serial": s,
                    "name": d.get("name") or s,
                    "online": d.get("status") in (1, "1", True, "online"),
                    "defence": bool(d.get("alarm_notify")),
                    "encrypted": bool(d.get("encrypted")),
                    "last_alarm_time": alarm_local(d),
                    "last_alarm_type": d.get("last_alarm_type_name"),
                    # so kenh (cam 2 mat = 2) - cua so cam cua DCB xep 2 goc canh nhau o hang duoi
                    "channels": d.get("supported_channels"),
                }
                for s, d in (cams or {}).items()
            ]
        elif op == "alarms":
            c.login()
            raw = c.get_alarminfo(req["serial"], limit=int(req.get("limit") or 5))
            items = find(raw, lambda d: "alarmId" in d or ("picUrl" in d and "alarmStartTime" in str(d.keys())), [])
            tz = cam_tz(c, req["serial"])
            res["alarms"] = [
                {
                    "id": str(a.get("alarmId") or a.get("msgId") or a.get("alarmStartTime") or ""),
                    "time": local_alarm_time(a, tz) or a.get("alarmStartTimeStr") or a.get("alarmStartTime"),
                    # sampleName co khi la mau chua dien ("{channelName} {alarmName}") -> dung alarmName
                    "type": next((v for v in (a.get("sampleName"), a.get("alarmName"), a.get("alarmTypeName"), a.get("alarmType")) if v and "{" not in str(v)), a.get("alarmType")),
                    "pic": a.get("picUrl") or "",
                    "encrypted": bool(a.get("isEncrypt")),
                }
                for a in items
            ]
        elif op == "image":
            c.login()
            res.update(save_image(c, req["url"], req.get("serial"), req.get("verify_code"), req["out"]))
        elif op == "snap":
            c.login()
            r = c.capture_picture(req["serial"], int(req.get("channel") or 1))
            url = first_url(r)
            if not url:
                res = {"ok": False, "reason": "no_url", "msg": "cam đã chụp nhưng Ezviz không trả link ảnh"}
            else:
                res.update(save_image(c, url, req["serial"], req.get("verify_code"), req["out"]))
        elif op == "defence":
            c.login()
            res["done"] = bool(c.set_camera_defence(req["serial"], 1 if req.get("enable") else 0))
        else:
            res = {"ok": False, "reason": "bad_op", "msg": f"lệnh lạ: {op}"}
    except EzvizAuthVerificationCode as e:
        res = {
            "ok": False,
            "reason": getattr(e, "reason", "verification_required") or "verification_required",
            "need_code": True,
            "code_sent": bool(getattr(e, "code_sent", False)),
            "channels": [int(x) for x in (getattr(e, "available_channels", ()) or ())],
            "msg": "cần mã xác minh",
        }
    except EzvizLoginError as e:
        res = {"ok": False, "reason": getattr(e, "reason", "login_failed") or "login_failed", "lock_minutes": getattr(e, "lock_minutes", None), "msg": "đăng nhập Ezviz bị từ chối"}
    except PyEzvizError as e:
        res = {"ok": False, "reason": type(e).__name__, "msg": str(e)[:300]}
    except Exception as e:  # noqa: BLE001 - tra loi gon cho DCB, khong lo mat khau
        res = {"ok": False, "reason": type(e).__name__, "msg": str(e)[:300]}
    try:
        tok = c.export_token()
        res["token"] = tok if tok.get("session_id") else None
    except Exception:  # noqa: BLE001
        res["token"] = None
    return res


def main():
    try:
        req = json.loads(sys.stdin.buffer.read().decode("utf-8"))
    except Exception:  # noqa: BLE001
        out({"ok": False, "reason": "bad_input", "msg": "đầu vào không phải JSON"})
        return
    out(run(req))


if __name__ == "__main__":
    main()
