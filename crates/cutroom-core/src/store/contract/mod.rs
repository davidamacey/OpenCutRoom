//! What [`Store`]'s methods answer, tested once for every database. A case gets an empty store and uses only the
//! methods of [`Store`] and the fixtures of [`super::test_support`], so it cannot depend on one database's SQL. Query
//! plans, migrations and files are the database's own tests, beside its SQL.

mod jobs;
mod media_facts;
mod sessions;
mod settings;
mod sound_facts;
mod suite_links;
mod takes;
mod text;
mod transcribe_links;

/// Makes one test of each case for each database. A case missing here is dead code, which the lint step refuses.
macro_rules! cases {
    ($($module:ident :: $case:ident,)+) => {
        mod sqlite {
            $(
                #[tokio::test]
                async fn $case() {
                    let (store, _dir) = crate::store::test_support::store().await;
                    super::$module::$case(store).await;
                }
            )+
        }

        #[cfg(feature = "postgres-tests")]
        mod postgres {
            $(
                #[tokio::test]
                async fn $case() {
                    super::$module::$case(crate::store::test_support::postgres_store().await).await;
                }
            )+
        }
    };
}

cases! {
    jobs::unfinished_jobs_are_one_projects_queued_and_running_ones_newest_first,
    jobs::recent_jobs_of_several_kinds_are_newest_first,
    jobs::jobs_page_by_keyset_and_filter_by_project,
    jobs::an_unreadable_result_shows_as_a_failed_job,
    jobs::a_new_job_removes_only_finished_jobs_past_retention,
    jobs::the_first_end_of_a_job_stands,
    jobs::restart_fails_unfinished_jobs,
    jobs::a_discarded_job_is_gone_and_no_other,
    jobs::a_cursor_that_names_no_row_is_refused,
    media_facts::marks_and_measurements_do_not_overwrite_each_other,
    sessions::sessions_expire_and_end,
    settings::settings_are_replaced_and_cleared,
    sound_facts::moments_page_best_first_by_keyset_and_filter,
    sound_facts::an_analysis_is_replaced_added_to_and_found_by_its_file,
    sound_facts::saves_of_one_item_at_once_leave_one_whole_analysis,
    suite_links::facts_are_read_back_for_the_media_asked_about,
    suite_links::a_batch_is_written_whole_or_not_at_all,
    suite_links::one_link_per_item,
    suite_links::the_last_of_a_repeated_link_in_a_batch_stands,
    takes::the_file_on_the_timeline_is_the_chosen_take,
    takes::without_a_match_the_take_used_last_is_chosen,
    takes::of_two_takes_of_one_file_the_used_one_is_chosen,
    takes::takes_list_per_clip_and_record_use,
    text::a_zero_character_is_left_out_of_text,
    text::an_id_with_a_zero_character_is_refused,
    transcribe_links::one_file_per_media_item,
}
