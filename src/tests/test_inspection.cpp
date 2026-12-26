#include "check.hpp"
#include "libs/business/app/inspection.hpp"
using namespace business::app::inspection;
using namespace business;
TEST_MAIN_BEGIN()
CASE(only_fresh_station_packets_update_occupancy); {
    Feed f; auto v=json::object();v.set("station_id","sim");v.set("sent_ms",10000);v.set("A",true);v.set("B",false);
    CHECK(!f.accept(v,"other",10000,1,3000));
    CHECK(f.accept(v,"sim",10500,100,3000));CHECK_EQ(f.current(2599),1);
    v.set("B",true); CHECK(!f.accept(v,"sim",10600,200,3000)); CHECK_EQ(f.current(2600),-1);
    v.set("sent_ms",12000); CHECK(!f.accept(v,"sim",18000,500,3000));
    v.set("sent_ms",18000); CHECK(f.accept(v,"sim",18000,501,3000));CHECK_EQ(f.current(501),3);
    v.set("sent_ms",18001);v.set("A",1); CHECK(!f.accept(v,"sim",18001,502,3000));
}
CASE(heights_use_the_current_belt_and_absolute_distance); {
    Policy p;p.empty[0]=520;p.empty[1]=600;p.min_distance=415;p.max_distance=565;
    CHECK(p.measurable(1,500));CHECK(p.measurable(1,420));CHECK(!p.measurable(1,501));
    CHECK(!p.measurable(1,419));CHECK(!p.measurable(2,420));CHECK(!p.measurable(2,570));
    CHECK(!p.measurable(0,500));CHECK(!p.measurable(1,-1));
}
CASE(dwell_includes_waits_but_collection_excludes_them); {
    Policy p; Schedule s;s.arrive(1,3,0);
    for(int i=0;i<=480;++i)s.frame(i*1000,true,2000);
    s.pause();CHECK_EQ(s.acquired,480000);
    for(int i=780;i<=1200;++i)s.frame(i*1000,true,2000);
    CHECK_EQ(s.acquired,p.round_ms);s.advance();CHECK_EQ(s.round,2u);
    CHECK_EQ(s.select(3,1,1799999,p),1);CHECK_EQ(s.select(3,1,1800000,p),2);
    s.arrive(2,3,1810000);CHECK_EQ(s.round,1u); CHECK_EQ(s.visit,2u);
    CHECK_EQ(s.select(3,2,3610000,p),1); CHECK_EQ(s.select(2,2,3610001,p),2);
    CHECK_EQ(s.select(3,2,3610002,p),2);CHECK_EQ(s.select(-1,2,3610003,p),0);
    CHECK_EQ(s.select(1,2,3610004,p),1);CHECK_EQ(s.select(0,2,3610005,p),0);
    s.frame(1,true,2000);s.frame(5000,true,2000);s.frame(5100,false,2000);s.frame(5200,true,2000);
    CHECK_EQ(s.rejected,1u);CHECK_EQ(s.acquired,0);
}
TEST_MAIN_RETURN()
