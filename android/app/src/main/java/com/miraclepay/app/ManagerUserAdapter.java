// MiraclePay Wave D — ManagerUserAdapter.java
// Clean-room implementation. Original code written for MiraclePay.
package com.miraclepay.app;

import android.content.Context;
import android.util.TypedValue;
import android.view.LayoutInflater;
import android.view.View;
import android.view.ViewGroup;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

import androidx.annotation.NonNull;
import androidx.recyclerview.widget.RecyclerView;

/**
 * RecyclerView adapter for the manager panel's read-only admin
 * users list ({@code GET /api/v1/admin/users}). No mutation actions
 * exist here by design — user management stays in the dashboard.
 */
public class ManagerUserAdapter
        extends RecyclerView.Adapter<ManagerUserAdapter.Holder> {

    private final List<ManagerData.UserItem> entries = new ArrayList<>();

    public void submitList(List<ManagerData.UserItem> list) {
        entries.clear();
        entries.addAll(ManagerData.copyOf(list));
        notifyDataSetChanged();
    }

    @NonNull
    @Override
    public Holder onCreateViewHolder(@NonNull ViewGroup parent, int viewType) {
        View view = LayoutInflater.from(parent.getContext())
                .inflate(R.layout.item_manager_user, parent, false);
        return new Holder(view);
    }

    @Override
    public void onBindViewHolder(@NonNull Holder holder, int position) {
        ManagerData.UserItem user = entries.get(position);
        Context context = holder.itemView.getContext();

        holder.nameText.setText(user.name.trim().isEmpty()
                ? user.email : user.name);
        holder.emailText.setText(user.email);

        String role = roleLabel(context, user.role);
        holder.roleText.setText(user.suspended
                ? context.getString(R.string.manager_user_role_suspended, role)
                : role);
        holder.roleText.setTextColor(resolveColor(context, user.suspended
                ? com.google.android.material.R.attr.colorError
                : com.google.android.material.R.attr.colorOnSurfaceVariant));
    }

    @Override
    public int getItemCount() {
        return entries.size();
    }

    /** Localised label for a server role; unknown values shown raw. */
    static String roleLabel(Context context, String role) {
        if (role == null) {
            return "";
        }
        switch (role.trim().toLowerCase(Locale.US)) {
            case "admin":
                return context.getString(R.string.manager_role_admin);
            case "merchant":
                return context.getString(R.string.manager_role_merchant);
            case "staff":
                return context.getString(R.string.manager_role_staff);
            case "customer":
                return context.getString(R.string.manager_role_customer);
            default:
                return role;
        }
    }

    private static int resolveColor(Context context, int attr) {
        TypedValue value = new TypedValue();
        context.getTheme().resolveAttribute(attr, value, true);
        return value.data;
    }

    static final class Holder extends RecyclerView.ViewHolder {
        final TextView nameText;
        final TextView emailText;
        final TextView roleText;

        Holder(@NonNull View itemView) {
            super(itemView);
            nameText = itemView.findViewById(R.id.managerUserNameText);
            emailText = itemView.findViewById(R.id.managerUserEmailText);
            roleText = itemView.findViewById(R.id.managerUserRoleText);
        }
    }
}
