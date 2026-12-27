#include "libs/business/app/inspection.hpp"
#include <cmath>

namespace business::app::inspection {
int Layout::map_feed(int mask) const {
    if (mask<0) return -1;
    int points=0;
    for (int i=0;i<3;++i) if (role[i]&mask) points|=point_bit(i+1);
    return points;
}
bool Layout::needs_c() const { return role[0]==4 || role[1]==4 || role[2]==4; }
int Layout::locate(unsigned inputs) const {
    int found=0;
    for (int i=0;i<3;++i) {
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
    if (feed<=0 || !point_bit(position)) { dual_since=-1; return 0; }
    const bool multiple=(feed & (feed-1)) != 0;
    if (!multiple || !(feed & point_bit(position))) dual_since=-1;
    if (feed & point_bit(position)) {
        if (!multiple) return position;
        if (dual_since<0) dual_since=now;
        if (now-dual_since<p.dwell_ms) return position;
    }
    for (int i=1;i<=3;++i) {
        const int next=(position-1+i)%3+1;
        if (feed & point_bit(next)) return next;
    }
    return 0;
}
void Schedule::arrive(int position, int feed, Tick now) {
    belt = position;
    ++visit;
    round = 0;
    advance();
    dual_since = feed>0 && (feed & (feed-1)) && (feed & point_bit(position)) ? now : -1;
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
bool Feed::accept(const json::Value& v, const std::string& station, Tick wall, Tick now, Tick ttl, bool three, bool preview) {
    if ((three && !v["C"].is_bool()) || (v.has("C") && !v["C"].is_bool())) return false;
    if (v.has("test") && (!v["test"].is_bool() || (v["test"].as_bool() && !preview))) return false;
    const double t = v["sent_ms"].as_number(-1);
    if (station.empty() || v["station_id"].as_string()!=station || !v["A"].is_bool() || !v["B"].is_bool() ||
        !std::isfinite(t) || std::floor(t)!=t || t<=stamp || t>wall+1000 || t<=wall-ttl) return false;
    stamp = static_cast<Tick>(t);
    until = now + ttl - (stamp < wall ? wall-stamp : 0);
    mask = (v["A"].as_bool()?1:0) | (v["B"].as_bool()?2:0) | (three && v["C"].as_bool()?4:0);
    return true;
}
} // namespace business::app::inspection
