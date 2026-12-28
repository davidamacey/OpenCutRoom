# shellcheck shell=bash
# The database side of opencutroom.sh (docs/design/15_postgresql_plan.md §6 and §7): the PostgreSQL database in backup
# and restore, `database move` and `database undo-move`. Source it after scripts/common.sh; it only defines things, and
# uses opencutroom.sh's own functions (require_env, stop_app, in_container, write_backup, start and the like). The
# `postgres` service is our own server or, with docker-compose.suite-db.yml, a client of the suite's; both take these
# commands.

DATABASE_DUMP=database.dump # in the data folder while a backup is packed, and in the archive
DB_STARTED=false            # this command started the database, so it stops it unless the app is started
DUMP_IN_DATA=false
DB_BACK=""         # the dump of before a restore, while the database may not go with the data folder
MOVE_FILES=""      # the compose files of an unfinished `database move`
MOVE_ADDED=false   # and whether it put PostgreSQL in COMPOSE_FILE
MOVE_COPYING=false # the database may hold the data

start_database() {
    [[ "$(service_state postgres)" == running* ]] || DB_STARTED=true
    docker compose up -d --wait --wait-timeout 300 postgres \
        || die "the database did not start; nothing was changed (see docker logs $(project_name)-postgres)"
}

stop_started_database() {
    [[ "$DB_STARTED" == true ]] || return 0
    DB_STARTED=false
    docker compose stop postgres
}

# dump_database: the app's schema as one custom-format archive on stdout. The schema is made first when it is not there
# (an install that never started), so there is always one to dump.
dump_database() {
    docker compose exec -T postgres psql -X -q -v ON_ERROR_STOP=1 -c "SET client_min_messages = warning" \
        -c "CREATE SCHEMA IF NOT EXISTS cutroom" < /dev/null >&2 \
        && docker compose exec -T postgres pg_dump -Fc --schema=cutroom < /dev/null
}

# load_database: replace the app's schema with the dump on stdin, in one transaction, so a failure leaves the database as
# it was. It needs no right to create or rename databases, so it also works on the suite's server. pg_restore writes its
# whole script first: piped straight into psql, a script cut off half way would be committed.
# https://www.postgresql.org/docs/18/app-pgrestore.html and app-psql.html (--single-transaction with -c and -f)
load_database() {
    docker compose exec -T postgres sh -c '
        set -eu
        script="$(mktemp)"
        trap '\''rm -f "$script"'\'' EXIT
        pg_restore --no-owner -f "$script"
        psql -X -q -v ON_ERROR_STOP=1 --single-transaction -c "SET client_min_messages = warning" \
            -c "DROP SCHEMA IF EXISTS cutroom CASCADE" -f "$script" > /dev/null
    '
}

# dump_into_data: the database beside the files it goes with, so that one archive holds both, of one age.
dump_into_data() {
    DUMP_IN_DATA=true
    dump_database | in_container sh -c "umask 077 && cat > /data/$DATABASE_DUMP" \
        || die "the database could not be dumped; nothing was written"
}

remove_dump_from_data() {
    in_container rm -f "/data/$DATABASE_DUMP" < /dev/null || log_warn "Could not remove $DATABASE_DUMP from the data folder"
    DUMP_IN_DATA=false
}

# remove_own_dump: the dump this command put in the data folder, once it is packed or the command ends.
remove_own_dump() {
    [[ "$DUMP_IN_DATA" != true ]] || remove_dump_from_data
}

# database_exit: what a command that ended early leaves to do, before the app is started again.
database_exit() {
    remove_own_dump
    settle_database
    leave_move
}

# check_dump ARCHIVE: the whole dump in it can be read, before anything is stopped.
check_dump() {
    tar -xzOf "$1" "./$DATABASE_DUMP" | docker compose exec -T postgres pg_restore -f /dev/null
}

# replace_database ARCHIVE: dump the present database as the way back, then load the archive's. From here until the data
# folder is replaced too, settle_database puts the old one back.
replace_database() {
    local way
    way="backups/before-restore_$(date +%Y%m%d_%H%M%S).dump"
    backups_folder
    PARTIAL_FILE="$way.part"
    (umask 077 && dump_database > "$PARTIAL_FILE") \
        || die "the present database could not be dumped; nothing was changed"
    mv "$PARTIAL_FILE" "$way"
    PARTIAL_FILE=""
    # A dump in the data folder marks a folder that has been replaced by the archive.
    remove_dump_from_data
    DB_BACK="$way"
    tar -xzOf "$1" "./$DATABASE_DUMP" | load_database || die "the database could not be loaded; nothing was changed"
}

# restored_database: the data folder and the database are both the archive's: the way back goes.
restored_database() {
    [[ -n "$DB_BACK" ]] || return 0
    local way="$DB_BACK"
    DB_BACK=""
    remove_dump_from_data
    rm -f "$way"
}

# settle_database: a restore ended early. The database must go with the data folder, whichever that is now.
settle_database() {
    [[ -n "$DB_BACK" ]] || return 0
    if in_container test -f "/data/$DATABASE_DUMP" < /dev/null; then
        restored_database
        return 0
    fi
    local way="$DB_BACK"
    DB_BACK=""
    if load_database < "$way"; then
        rm -f "$way"
    else
        keep_app_stopped
        log_error "The database could not be put back and holds the backup's rows, so the app stays stopped. The \
database of before is in $way: with the database running, load it with pg_restore, then ./opencutroom.sh start"
    fi
}

# data_has TEST NAME: `test TEST NAME` in the data folder, which only user 1000 may be able to read.
data_has() {
    local status=0
    in_container test "$1" "/data/$2" < /dev/null || status=$?
    ((status < 2)) || die "could not look into the data folder (docker compose run failed)"
    return "$status"
}

has_unmoved_store() {
    data_has -s cutroom.sqlite || data_has -s tool_keys.sqlite
}

# The shell's COMPOSE_FILE wins over .env's, so what a move writes there would have no effect.
refuse_shell_compose_file() {
    [[ -z "${COMPOSE_FILE:-}" ]] || die "unset COMPOSE_FILE first: this command changes it in .env, and the shell's wins"
}

# database_has_rows: t when a table of ours has a row, else f. `instance` and the migrations' history are the server's.
database_has_rows() {
    docker compose exec -T postgres psql -X -q -At -v ON_ERROR_STOP=1 -c "SELECT EXISTS (SELECT FROM pg_tables
        WHERE schemaname = 'cutroom' AND tablename <> 'instance' AND tablename NOT LIKE '%schema_history'
        AND xpath_exists('/table/row', query_to_xml(format('SELECT 1 FROM cutroom.%I LIMIT 1', tablename),
            false, false, '')))" < /dev/null
}

# empty_database_hint SUITE: how to empty a database that a move refuses, on our own server or (true) the suite's.
empty_database_hint() {
    local how
    how="docker rm -f $(project_name)-postgres && docker volume rm $(database_volume)"
    [[ "$1" != true ]] \
        || how="docker compose up -d --wait postgres && docker compose exec postgres psql -c 'DROP SCHEMA cutroom CASCADE'"
    printf '%s\n' "If nothing in it is needed (an earlier move left it there), empty it with: $how"
}

# database_move: docs/design/15_postgresql_plan.md §7. The copy itself is `cutroom database move`: one transaction into
# an empty database, checked, then the SQLite files renamed to *.moved. PostgreSQL goes into COMPOSE_FILE before the
# copy, so a move cut off anywhere leaves an app that refuses to start and names this command, never an empty store.
database_move() {
    require_env
    refuse_running_job
    repair_claude_path
    refuse_shell_compose_file
    data_dir > /dev/null
    if ! has_unmoved_store; then
        if uses_postgres; then
            log_success "This install already keeps its data in PostgreSQL: nothing to move. Starting the app"
            # A run that was killed leaves the app down, though its copy can end well by itself.
            start
            return 0
        fi
        ! data_has -e cutroom.sqlite.moved || die "this data folder was moved already (cutroom.sqlite.moved): add \
docker-compose.postgres.yml to COMPOSE_FILE in .env, or go back with ./opencutroom.sh database undo-move"
    fi
    local files file suite=false
    files="$(compose_files | paste -sd: -)"
    uses_postgres || files+=":docker-compose.postgres.yml"
    ! uses_suite_database || suite=true
    backups_folder
    check_backup_room
    make_db_password "$suite" true
    # Before the app is stopped, so that a database that does not start costs no downtime.
    COMPOSE_FILE="$files" start_database
    MOVE_FILES="$files"
    # Before the app is stopped: the copy takes an empty database only. A move that was cut off left PostgreSQL in
    # COMPOSE_FILE and the app down, and its rows are for the copy to compare.
    if ! uses_postgres || [[ "$(service_state "$SERVICE")" == "running healthy" ]]; then
        local held
        held="$(COMPOSE_FILE="$files" database_has_rows)" || die "could not look into the database; nothing was changed"
        [[ "$held" != t ]] || die "the database already holds data, and a move fills an empty one; nothing was changed. \
$(empty_database_hint "$suite")"
    fi
    file="backups/opencutroom_$(date +%Y%m%d_%H%M%S)"
    stop_app
    write_backup "$file"
    if ! uses_postgres; then
        MOVE_ADDED=true
        add_overlay docker-compose.postgres.yml
    fi
    local status=0
    MOVE_COPYING=true
    one_off "$SERVICE" cutroom database move < /dev/null || status=$?
    case "$status" in
        0) ;;
        # Nothing was moved: the command's own 1 (2: an image that has no such command), or docker's before it ran.
        1 | 2 | 125 | 126 | 127)
            MOVE_COPYING=false
            die "the move failed and nothing was moved (the reason is above). If it says that the database is not empty: \
$(empty_database_hint "$suite")"
            ;;
        # 3: an unconfirmed commit or a failed rename. A kill says as little about where the data is.
        *) die "the move did not finish (exit $status; the reason is above)" ;;
    esac
    MOVE_FILES=""
    log_success "The data is in PostgreSQL. The SQLite files are kept as *.moved in the data folder"
    start_again
}

# leave_move: a move ended early. The install goes back to SQLite, unless the database may hold the data: then SQLite
# must take no new rows, and the app stays stopped until a rerun has finished the move.
leave_move() {
    local files="$MOVE_FILES"
    [[ -n "$files" ]] || return 0
    MOVE_FILES=""
    if [[ "$MOVE_COPYING" == true ]]; then
        keep_app_stopped
        DB_STARTED=false
        log_error "The data may be in PostgreSQL already, so the app stays stopped: run ./opencutroom.sh database move \
again, which finishes it (then ./opencutroom.sh start, if it says there is nothing left to move)"
    else
        COMPOSE_FILE="$files" stop_started_database || log_warn "Could not stop the database"
        [[ "$MOVE_ADDED" != true ]] || remove_overlay docker-compose.postgres.yml
    fi
}

database_undo_move() {
    require_env
    refuse_running_job
    repair_claude_path
    refuse_shell_compose_file
    data_dir > /dev/null
    data_has -e cutroom.sqlite.moved \
        || die "there is no move to undo: the data folder has no cutroom.sqlite.moved"
    if data_has -s cutroom.sqlite || { data_has -e tool_keys.sqlite.moved && data_has -s tool_keys.sqlite; }; then
        die "a SQLite store was written since the move: the old one would overwrite it"
    fi
    log_warn "Settings, jobs and takes made since the move are lost. Projects, timelines and media are not touched."
    confirm "Go back to the SQLite store of before the move?" || die "cancelled"
    stop_app
    in_container bash -c 'set -eu; cd /data; for name in cutroom.sqlite tool_keys.sqlite; do
        [[ ! -e $name.moved ]] || mv -f -- "$name.moved" "$name"; done' < /dev/null \
        || die "the SQLite files could not be renamed back"
    remove_overlay docker-compose.suite-db.yml
    remove_overlay docker-compose.postgres.yml
    log_success "Back on the SQLite store. The PostgreSQL database is kept (our own: the volume $(database_volume); \
delete it before another move: docker volume rm $(database_volume))"
    start_again
}

database_command() {
    case "${1:-}" in
        move) database_move ;;
        undo-move) database_undo_move ;;
        *) die "usage: ./opencutroom.sh database move | database undo-move" ;;
    esac
}
