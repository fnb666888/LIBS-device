#include "libs/business/app/inspection.hpp"
#include <cmath>

namespace business::app::inspection {
int Layout::locate(unsigned inputs) const {
    int found=0;
    for (int i=0;i<2;++i) {
        if (!sensor[i] || ((inputs&sensor[i])!=0)==active_low) continue;
        if (found) return 0;
        found=i+1;
    }
    return found;
}
int Layout::travel(int from,int to) const {
    return point_bit(from) && point_bit(to) && from!=to ? duration[from-1][to-1] : 0;
}
int Schedule::select(int feed, int position, Tick now, const Policy& p) {
    if (!point_bit(position) || feed<0 || feed>3) { dual_since=-1;return 0; }
    if (feed!=3) { dual_since=-1; return feed; }
    if (dual_since<0) dual_since=now;
    return now-dual_since>=p.dwell_ms ? 3-position : position;
}
void Schedule::arrive(int position, int feed, Tick now) {
    belt = position;
    ++visit;
    round = 0;
    advance();
    dual_since = feed==3 ? now : -1;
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
bool Feed::accept(const json::Value& v, const std::string& station, Tick wall, Tick now, Tick ttl,
                  bool preview, bool events_only) {
    if (v.has("test") && (!v["test"].is_bool() || (v["test"].as_bool() && !preview))) return false;
    const double t = v["sent_ms"].as_number(-1);
    if (station.empty() || v["station_id"].as_string()!=station || !std::isfinite(t) ||
        std::floor(t)!=t || t<=0 || t>wall+1000 || t<=wall-ttl) return false;
    if (v.has("event") || v.has("belt")) {
        // The age limit applies at the time of receipt only. A start does not expire in silence.
        if ((!preview && !events_only) || v.has("A") || v.has("B") || v.has("C")) return false;
        const auto& belt=v["belt"].as_string();
        const auto& action=v["event"].as_string();
        const int b=belt=="A"?1:belt=="B"?2:0;
        if (!b || (action!="start" && action!="end") || t<=event_stamp[b-1]) return false;
        stamp=event_stamp[b-1]=static_cast<Tick>(t);
        event_belt=b;event_start=action=="start";
        if (!event_count) mask=0;
        ++event_count;
        if (event_start) mask|=point_bit(b); else mask&=~point_bit(b);
        return true;
    }
    if (events_only || event_count || t<=stamp || !v["A"].is_bool() || !v["B"].is_bool() ||
        v.has("C")) return false;
    stamp = static_cast<Tick>(t);
    until = now + ttl - (stamp < wall ? wall-stamp : 0);
    mask = (v["A"].as_bool()?1:0) | (v["B"].as_bool()?2:0);
    return true;
}
} // namespace business::app::inspection
