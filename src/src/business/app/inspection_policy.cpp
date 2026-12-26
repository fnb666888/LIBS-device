#include "libs/business/app/inspection.hpp"
#include <cmath>

namespace business::app::inspection {
int Schedule::select(int feed, int position, Tick now, const Policy& p) {
    if (feed != 3) {
        dual_since = -1;
        return feed > 0 ? feed : 0;
    }
    if (!position) return 0;
    if (dual_since < 0) dual_since = now;
    return now - dual_since >= p.dwell_ms ? 3 - position : position;
}
void Schedule::arrive(int position, int feed, Tick now) {
    belt = position;
    ++visit;
    round = 0;
    advance();
    dual_since = feed == 3 ? now : -1;
}
void Schedule::advance() {
    ++round;
    acquired = 0;
    frames = rejected = 0;
    pause();
}
void Schedule::frame(Tick now, bool ok, Tick max_gap) {
    if (!ok) { ++rejected; pause(); return; }
    if (previous_frame >= 0 && now > previous_frame && now-previous_frame <= max_gap)
        acquired += now-previous_frame;
    ++frames;
    previous_frame = now;
}
bool Feed::accept(const json::Value& v, const std::string& station, Tick wall, Tick now, Tick ttl) {
    const double t = v["sent_ms"].as_number(-1);
    if (station.empty() || v["station_id"].as_string()!=station || !v["A"].is_bool() || !v["B"].is_bool() ||
        !std::isfinite(t) || std::floor(t)!=t || t<=stamp || t>wall+1000 || t<=wall-ttl) return false;
    stamp = static_cast<Tick>(t);
    until = now + ttl - (stamp < wall ? wall-stamp : 0);
    mask = (v["A"].as_bool()?1:0) | (v["B"].as_bool()?2:0);
    return true;
}
} // namespace business::app::inspection
