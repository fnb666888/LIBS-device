#pragma once
#include <QFrame>
#include <QHash>
#include <QJsonObject>
#include <QVector>
#include "pipe_client.hpp"
class QLabel;
class QPushButton;
class QComboBox;
class QDoubleSpinBox;
class QCheckBox;
class QLineEdit;
class QTimer;
class QVBoxLayout;

namespace libs::ui {
class CalibrationPanel final : public QFrame {
public:
    CalibrationPanel(const PipeClient& client, QWidget* parent);
    void set_availability(bool manual, bool forward, bool reverse);
    void stop_motor();
    void show_feed(bool preview);
    int feed_offset() const;
protected:
    void showEvent(QShowEvent*) override;
    void hideEvent(QHideEvent*) override;
private:
    using Reply=std::function<void(const QJsonObject&,bool,const QString&)>;
    void call(const QString&,QJsonObject,Reply);
    void read(const QString& action);
    void show_live(const QJsonObject& data);
    void refresh_controls();
    void update_routes();
    QString motion(const QString& pair) const;
    QJsonObject draft() const;
    void load(const QJsonObject&);
    void sample(int index);
    void trial(const QString& pair);
    void request(const QString& action);
    void make_motion(QVBoxLayout*);
    void make_points(QVBoxLayout*);
    void make_signal(QVBoxLayout*);
    QDoubleSpinBox* number(QString key, double max, const QString& suffix, int digits=0);
    QComboBox* choice(QString key, const QStringList& labels, const QStringList& values);
    PipeClient client_;
    QWidget *form_{}, *feed_{};
    QLabel *live_{}, *note_{}, *network_{}, *station_{}, *elapsed_{}, *height_[2]{}, *point_[2]{};
    QPushButton *save_{}, *probe_{}, *run_[2]{}, *adopt_{}, *sample_[2]{}, *toggle_{};
    QComboBox *profile_{};
    QCheckBox *verify_{}, *inverted_{}, *auto_{};
    QLineEdit *local_{}, *source_{};
    QTimer* ticker_{};
    QHash<QString,QDoubleSpinBox*> fields_;
    QHash<QString,QComboBox*> combos_;
    QJsonObject last_, completed_;
    bool reading_=false, loaded_=false, pending_=false, tracking_=false, saving_=false;
    bool manual_=false, forward_=false, reverse_=false, preview_=false, listening_=false;
    quint64 revision_=0; // Ignore live replies started before a new sample, jog, save or page change.
    int collecting_=-1, last_counter_=-1, requested_ms_=0;
    double last_stamp_=0, previous_jog_=0;
    QString tracked_, requested_action_;
    QVector<int> samples_;
};
} // namespace libs::ui
